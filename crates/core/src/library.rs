use std::fs::{self, File};
use std::str::FromStr;
use std::time::{SystemTime, Duration};
use std::path::{PathBuf, Path};
use std::collections::BTreeSet;
use std::io::{Error as IoError, ErrorKind};
use walkdir::WalkDir;
use indexmap::IndexMap;
use fxhash::{FxHashMap, FxHashSet, FxBuildHasher};
use chrono::{Local, DateTime};
use anyhow::{Error, bail, format_err};
use crate::metadata::{Info, ReaderInfo, FileInfo, BookQuery, SimpleStatus, SortMethod};
use crate::metadata::{sort, sorter, extract_metadata_from_document};
use crate::settings::{LibraryMode, LibrarySettings, ImportSettings};
use crate::document::file_kind;
use crate::helpers::{Fingerprint, Fp, save_json, load_json, IsHidden};

pub const METADATA_FILENAME: &str = ".metadata.json";
pub const FAT32_EPOCH_FILENAME: &str = ".fat32-epoch";
pub const READING_STATES_DIRNAME: &str = ".reading-states";
pub const THUMBNAIL_PREVIEWS_DIRNAME: &str = ".thumbnail-previews";

pub struct Library {
    pub home: PathBuf,
    pub mode: LibraryMode,
    content_path: Option<PathBuf>,
    pub db: IndexMap<Fp, Info, FxBuildHasher>,
    pub paths: FxHashMap<PathBuf, Fp>,
    pub reading_states: FxHashMap<Fp, ReaderInfo>,
    pub modified_reading_states: FxHashSet<Fp>,
    pub has_db_changed: bool,
    pub fat32_epoch: SystemTime,
    pub sort_method: SortMethod,
    pub reverse_order: bool,
    pub show_hidden: bool,
}

// Only the book browser and importer are scoped; storage and reading-state
// paths remain relative to the original library home.
fn in_content_path(scope: Option<&Path>, relative: &Path, directory: bool) -> bool {
    scope.map_or(true, |scope| relative.starts_with(scope) || (directory && scope.starts_with(relative)))
}

impl Library {
    pub fn from_settings(settings: &LibrarySettings) -> Result<Self, Error> {
        if let Some(path) = &settings.content_path {
            if path.as_os_str().is_empty() || path.components().any(|c|
                !matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir)) {
                bail!("Library content-path must be a relative folder inside the library.");
            }
        }
        let mut library = Self::new(&settings.path, settings.mode)?;
        library.content_path = settings.content_path.clone();
        Ok(library)
    }

    pub fn new<P: AsRef<Path>>(home: P, mode: LibraryMode) -> Result<Self, Error> {
        if let Err(e) = fs::create_dir(&home) {
            if e.kind() != ErrorKind::AlreadyExists {
                bail!(e);
            }
        }

        let path = home.as_ref().join(METADATA_FILENAME);
        let mut db;
        if mode == LibraryMode::Database {
            match load_json::<IndexMap<Fp, Info, FxBuildHasher>, _>(&path) {
                Err(e) => {
                    if e.downcast_ref::<IoError>().map(|e| e.kind()) != Some(ErrorKind::NotFound) {
                        bail!(e);
                    } else {
                        db = IndexMap::with_capacity_and_hasher(0, FxBuildHasher::default());
                    }
                },
                Ok(v) => db = v,
            }
        } else {
            db = IndexMap::with_capacity_and_hasher(0, FxBuildHasher::default());
        }

        let mut reading_states = FxHashMap::default();

        let path = home.as_ref().join(READING_STATES_DIRNAME);
        if let Err(e) = fs::create_dir(&path) {
            if e.kind() != ErrorKind::AlreadyExists {
                bail!(e);
            }
        }

        for entry in fs::read_dir(&path)? {
            let entry = entry?;
            let path = entry.path();
            if let Some(fp) = path.file_stem().and_then(|v| v.to_str())
                                  .and_then(|v| Fp::from_str(v).ok()) {
                if let Ok(reader_info) = load_json(path).map_err(|e| eprintln!("Can't load reading state: {:#}.", e)) {
                    if mode == LibraryMode::Database {
                        if let Some(info) = db.get_mut(&fp) {
                            info.reader = Some(reader_info);
                        } else {
                            eprintln!("Unknown fingerprint: {}.", fp);
                        }
                    } else {
                        reading_states.insert(fp, reader_info);
                    }
                }
            }
        }

        let path = home.as_ref().join(THUMBNAIL_PREVIEWS_DIRNAME);
        if !path.exists() {
            fs::create_dir(&path).ok();
        }

        let paths = if mode == LibraryMode::Database {
            db.iter().map(|(fp, info)| (info.file.path.clone(), *fp)).collect()
        } else {
            FxHashMap::default()
        };

        let path = home.as_ref().join(FAT32_EPOCH_FILENAME);
        if !path.exists() {
            let file = File::create(&path)?;
            file.set_modified(std::time::UNIX_EPOCH + Duration::from_secs(315_532_800))?;
        }

        let fat32_epoch = path.metadata()?.modified()?;

        let sort_method = SortMethod::Opened;

        Ok(Library {
            home: home.as_ref().to_path_buf(),
            mode,
            content_path: None,
            db,
            paths,
            reading_states,
            modified_reading_states: FxHashSet::default(),
            has_db_changed: false,
            fat32_epoch,
            sort_method,
            reverse_order: sort_method.reverse_order(),
            show_hidden: false,
        })
    }

    pub fn list<P: AsRef<Path>>(&self, prefix: P, query: Option<&BookQuery>, skip_files: bool) -> (Vec<Info>, BTreeSet<PathBuf>) {
        let mut dirs = BTreeSet::new();
        let mut files = Vec::new();

        match self.mode {
            LibraryMode::Database => {
                let relat_prefix = prefix.as_ref().strip_prefix(&self.home)
                                         .unwrap_or_else(|_| prefix.as_ref());
                for (_, info) in self.db.iter() {
                    if !in_content_path(self.content_path.as_deref(), &info.file.path, false) { continue; }
                    if let Ok(relat) = info.file.path.strip_prefix(relat_prefix) {
                        let mut compos = relat.components();
                        let mut first = compos.next();
                        // `first` is a file.
                        if compos.next().is_none() {
                            first = None;
                        }
                        if let Some(child) = first {
                            dirs.insert(prefix.as_ref().join(child.as_os_str()));
                        }
                        if skip_files {
                            continue;
                        }
                        if query.map_or(true, |q| q.is_match(info)) {
                            files.push(info.clone());
                        }
                    }
                }
            },
            LibraryMode::Filesystem => {
                if !prefix.as_ref().is_dir() {
                    return (files, dirs);
                }

                let max_depth = if query.is_some() {
                    usize::MAX
                } else {
                    1
                };

                for entry in WalkDir::new(prefix.as_ref())
                                     .min_depth(1)
                                     .max_depth(max_depth)
                                     .into_iter()
                                     .filter_entry(|e| (self.show_hidden || !e.is_hidden()) &&
                                         in_content_path(self.content_path.as_deref(),
                                             e.path().strip_prefix(&self.home).unwrap_or(e.path()), e.file_type().is_dir())) {
                    if entry.is_err() {
                        continue;
                    }
                    let entry = entry.unwrap();
                    let path = entry.path();

                    if path.is_dir() {
                        if entry.depth() == 1 {
                            dirs.insert(path.to_path_buf());
                        }
                    } else {
                        let relat = path.strip_prefix(&self.home)
                                        .unwrap_or(path);
                        if skip_files || query.map_or(false, |q| {
                            relat.to_str().map_or(true, |s| !q.is_simple_match(s))
                        }) {
                            continue;
                        }

                        let kind = file_kind(&path).unwrap_or_default();
                        let md = entry.metadata().unwrap();
                        let size = md.len();
                        let fp = md.fingerprint(self.fat32_epoch).unwrap();
                        let file = FileInfo {
                            path: relat.to_path_buf(),
                            kind,
                            size,
                        };
                        let secs = (*fp >> 32) as i64;
                        let nsecs = ((*fp & ((1<<32) - 1)) % 1_000_000_000) as u32;
                        let added = DateTime::from_timestamp(secs, nsecs).unwrap().naive_utc();
                        let info = Info {
                            file,
                            added,
                            reader: self.reading_states.get(&fp).cloned(),
                            .. Default::default()
                        };

                        files.push(info);
                    }
                }

                sort(&mut files, self.sort_method, self.reverse_order);
            },
        }

        (files, dirs)
    }

    pub fn import(&mut self, settings: &ImportSettings) {
        if self.mode == LibraryMode::Filesystem {
            return;
        }

        let home = self.home.clone();
        let scope = self.content_path.clone();
        // FAT directory timestamps miss in-place edits. Check each candidate once,
        // then reconcile only unseen fingerprints instead of statting the DB again.
        let mut seen = FxHashSet::default();
        let mut complete = true;
        for entry in WalkDir::new(&home).min_depth(1).into_iter()
                             .filter_entry(|e| !e.is_hidden() && in_content_path(scope.as_deref(),
                                 e.path().strip_prefix(&home).unwrap_or(e.path()), e.file_type().is_dir())) {
            let Ok(entry) = entry else { complete = false; continue };
            if entry.file_type().is_dir() { continue; }
            let path = entry.path();
            let relat = path.strip_prefix(&home).unwrap_or(path);
            let known = self.paths.get(relat).copied();
            if known.is_none() && !settings.allowed_kinds.contains(&file_kind(path).unwrap_or_default()) {
                continue;
            }
            let Ok(md) = entry.metadata() else { complete = false; continue };
            let Ok(fp) = md.fingerprint(self.fat32_epoch) else { complete = false; continue };
            seen.insert(fp);
            if known == Some(fp) { continue; }

            // The fingerprint is known: update the path if it changed.
            if self.db.contains_key(&fp) {
                if relat != self.db[&fp].file.path {
                    println!("Update path for {}: {} → {}.",
                             fp, self.db[&fp].file.path.display(), relat.display());
                    self.paths.remove(&self.db[&fp].file.path);
                    self.paths.insert(relat.to_path_buf(), fp);
                    self.db[&fp].file.path = relat.to_path_buf();
                    self.has_db_changed = true;
                }
            // The path is known: update the fp.
            } else if let Some(fp2) = known {
                println!("Update fingerprint for {}: {} → {}.", relat.display(), fp2, fp);
                let mut info = self.db.swap_remove(&fp2).unwrap();
                if settings.sync_metadata && settings.metadata_kinds.contains(&info.file.kind) {
                    extract_metadata_from_document(&self.home, &mut info);
                }
                self.db.insert(fp, info);
                self.db[&fp].file.size = md.len();
                self.paths.insert(relat.to_path_buf(), fp);
                let rp1 = self.reading_state_path(fp2);
                let rp2 = self.reading_state_path(fp);
                fs::rename(rp1, rp2).ok();
                let tpp = self.thumbnail_preview_path(fp2);
                if tpp.exists() {
                    fs::remove_file(tpp).ok();
                }
                self.has_db_changed = true;
            } else {
                let fp1 = self.fat32_epoch.checked_sub(Duration::from_secs(1))
                              .and_then(|epoch| md.fingerprint(epoch).ok()).unwrap_or(fp);
                let fp2 = self.fat32_epoch.checked_add(Duration::from_secs(1))
                              .and_then(|epoch| md.fingerprint(epoch).ok()).unwrap_or(fp);

                let nfp = if fp1 != fp && self.db.contains_key(&fp1) {
                    Some(fp1)
                } else if fp2 != fp && self.db.contains_key(&fp2) {
                    Some(fp2)
                } else {
                    None
                };

                // On a FAT32 file system, the modification time has a two-second precision.
                // This might be the reason why the modification time of a file can sometimes
                // drift by one second, when the file is created within an operating system
                // and moved within another.
                if let Some(nfp) = nfp {
                    println!("Update fingerprint for {}: {} → {}.", self.db[&nfp].file.path.display(), nfp, fp);
                    let info = self.db.swap_remove(&nfp).unwrap();
                    self.db.insert(fp, info);
                    let rp1 = self.reading_state_path(nfp);
                    let rp2 = self.reading_state_path(fp);
                    fs::rename(rp1, rp2).ok();
                    let tp1 = self.thumbnail_preview_path(nfp);
                    let tp2 = self.thumbnail_preview_path(fp);
                    fs::rename(tp1, tp2).ok();
                    if relat != self.db[&fp].file.path {
                        println!("Update path for {}: {} → {}.",
                                 fp, self.db[&fp].file.path.display(), relat.display());
                        self.paths.remove(&self.db[&fp].file.path);
                        self.paths.insert(relat.to_path_buf(), fp);
                        self.db[&fp].file.path = relat.to_path_buf();
                    }
                // We found a new file: add it to the db.
                } else {
                    let kind = file_kind(&path).unwrap_or_default();
                    if !settings.allowed_kinds.contains(&kind) {
                        continue;
                    }
                    println!("Add new entry: {}, {}.", fp, relat.display());
                    let size = md.len();
                    let file = FileInfo {
                        path: relat.to_path_buf(),
                        kind,
                        size,
                    };
                    let mut info = Info {
                        file,
                        .. Default::default()
                    };
                    if settings.metadata_kinds.contains(&info.file.kind) {
                        extract_metadata_from_document(&self.home, &mut info);
                    }
                    self.db.insert(fp, info);
                    self.paths.insert(relat.to_path_buf(), fp);
                }

                self.has_db_changed = true;
            }
        }

        // Never interpret an unreadable directory as a batch deletion.
        if !complete || (seen.len() == self.db.len() && seen.iter().all(|fp| self.db.contains_key(fp))) {
            return;
        }
        let home = &self.home;
        let len = self.db.len();

        self.db.retain(|fp, info| {
            if seen.contains(fp) { return true; }
            let path = home.join(&info.file.path);
            if path.try_exists().unwrap_or(true) {
                true
            } else {
                println!("Remove entry: {}, {}.", fp, info.file.path.display());
                false
            }
        });

        if self.db.len() != len {
            self.has_db_changed = true;
            let db = &self.db;
            self.paths.retain(|_, fp| db.contains_key(fp));
            self.modified_reading_states.retain(|fp| db.contains_key(fp));

            let reading_states_dir = home.join(READING_STATES_DIRNAME);
            let thumbnail_previews_dir = home.join(THUMBNAIL_PREVIEWS_DIRNAME);
            for entry in fs::read_dir(&reading_states_dir).unwrap()
                            .chain(fs::read_dir(&thumbnail_previews_dir).unwrap()) {
                if entry.is_err() {
                    continue;
                }
                let entry = entry.unwrap();
                if let Some(fp) = entry.path().file_stem()
                                       .and_then(|v| v.to_str())
                                       .and_then(|v| Fp::from_str(v).ok()) {
                    if !self.db.contains_key(&fp) {
                        fs::remove_file(entry.path()).ok();
                    }
                }
            }
        }
    }

    pub fn add_document(&mut self, info: Info) {
        let path = self.home.join(&info.file.path);
        let md = path.metadata().unwrap();
        let fp = md.fingerprint(self.fat32_epoch).unwrap();

        if info.reader.is_some() {
            self.modified_reading_states.insert(fp);
        }

        if self.mode == LibraryMode::Database {
            self.paths.insert(info.file.path.clone(), fp);
            self.db.insert(fp, info);
            self.has_db_changed = true;
        } else {
            if let Some(reader_info) = info.reader {
                self.reading_states.insert(fp, reader_info);
            }
        }
    }

    pub fn rename<P: AsRef<Path>>(&mut self, path: P, file_name: &str) -> Result<(), Error> {
        let src = self.home.join(path.as_ref());

        let fp = self.paths.remove(path.as_ref()).or_else(|| {
           src.metadata().ok()
              .and_then(|md| md.fingerprint(self.fat32_epoch).ok())
        }).ok_or_else(|| format_err!("can't get fingerprint of {}", path.as_ref().display()))?;

        let mut dest = src.clone();
        dest.set_file_name(file_name);
        fs::rename(&src, &dest)?;

        if self.mode == LibraryMode::Database {
            let new_path = dest.strip_prefix(&self.home)?;
            self.paths.insert(new_path.to_path_buf(), fp);
            if let Some(info) = self.db.get_mut(&fp) {
                info.file.path = new_path.to_path_buf();
                self.has_db_changed = true;
            }
        }

        Ok(())
    }

    pub fn remove<P: AsRef<Path>>(&mut self, path: P) -> Result<(), Error> {
        let full_path = self.home.join(path.as_ref());

        let fp = self.paths.get(path.as_ref()).cloned().or_else(|| {
           full_path.metadata().ok()
                    .and_then(|md| md.fingerprint(self.fat32_epoch).ok())
        }).ok_or_else(|| format_err!("can't get fingerprint of {}", path.as_ref().display()))?;

        if full_path.exists() {
            fs::remove_file(&full_path)?;
        }

        if let Some(parent) = full_path.parent() {
            if parent != self.home {
                fs::remove_dir(parent).ok();
            }
        }

        let rsp = self.reading_state_path(fp);
        if rsp.exists() {
            fs::remove_file(rsp)?;
        }

        let tpp = self.thumbnail_preview_path(fp);
        if tpp.exists() {
            fs::remove_file(tpp)?;
        }

        if self.mode == LibraryMode::Database {
            self.paths.remove(path.as_ref());
            if self.db.shift_remove(&fp).is_some() {
                self.has_db_changed = true;
            }
        } else {
            self.reading_states.remove(&fp);
        }

        self.modified_reading_states.remove(&fp);

        Ok(())
    }

    pub fn copy_to<P: AsRef<Path>>(&mut self, path: P, other: &mut Library) -> Result<(), Error> {
        let src = self.home.join(path.as_ref());

        if !src.exists() {
            return Err(format_err!("can't copy non-existing file {}", path.as_ref().display()));
        }

        let md = src.metadata()?;
        let fp = self.paths.get(path.as_ref()).cloned()
                     .or_else(|| md.fingerprint(self.fat32_epoch).ok())
                     .ok_or_else(|| format_err!("can't get fingerprint of {}", path.as_ref().display()))?;

        let mut dest = other.home.join(path.as_ref());
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }

        if dest.exists() {
            let prefix = Local::now().format("%Y%m%d_%H%M%S ");
            let name = dest.file_name().and_then(|name| name.to_str())
                           .map(|name| prefix.to_string() + name)
                           .ok_or_else(|| format_err!("can't compute new name for {}", dest.display()))?;
            dest.set_file_name(name);
        }

        fs::copy(&src, &dest)?;
        {
            let fdest = File::open(&dest)?;
            fdest.set_modified(md.modified()?)?;
        }

        let rsp_src = self.reading_state_path(fp);
        if rsp_src.exists() {
            let rsp_dest = other.reading_state_path(fp);
            fs::copy(&rsp_src, &rsp_dest)?;
        }

        let tpp_src = self.thumbnail_preview_path(fp);
        if tpp_src.exists() {
            let tpp_dest = other.thumbnail_preview_path(fp);
            fs::copy(&tpp_src, &tpp_dest)?;
        }

        if other.mode == LibraryMode::Database {
            let info = self.db.get(&fp).cloned()
                           .or_else(||
                               self.reading_states.get(&fp).cloned()
                                   .map(|reader_info| Info {
                                       file: FileInfo {
                                           size: md.len(),
                                           kind: file_kind(&dest).unwrap_or_default(),
                                           .. Default::default()
                                       },
                                       reader: Some(reader_info),
                                       .. Default::default()
                                   })
                           );
            if let Some(mut info) = info {
                let dest_path = dest.strip_prefix(&other.home)?;
                info.file.path = dest_path.to_path_buf();
                other.db.insert(fp, info);
                other.paths.insert(dest_path.to_path_buf(), fp);
                other.has_db_changed = true;
            }
        } else {
            let reader_info = self.reading_states.get(&fp).cloned()
                                  .or_else(|| self.db.get(&fp).cloned()
                                                  .and_then(|info| info.reader));
            if let Some(reader_info) = reader_info {
                other.reading_states.insert(fp, reader_info);
            }
        }

        other.modified_reading_states.insert(fp);

        Ok(())
    }

    pub fn move_to<P: AsRef<Path>>(&mut self, path: P, other: &mut Library) -> Result<(), Error> {
        let src = self.home.join(path.as_ref());

        if !src.exists() {
            return Err(format_err!("can't move non-existing file {}", path.as_ref().display()));
        }

        let md = src.metadata()?;
        let fp = self.paths.get(path.as_ref()).cloned()
                     .or_else(|| md.fingerprint(self.fat32_epoch).ok())
                     .ok_or_else(|| format_err!("can't get fingerprint of {}", path.as_ref().display()))?;

        let src = self.home.join(path.as_ref());
        let mut dest = other.home.join(path.as_ref());
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }

        if dest.exists() {
            let prefix = Local::now().format("%Y%m%d_%H%M%S ");
            let name = dest.file_name().and_then(|name| name.to_str())
                           .map(|name| prefix.to_string() + name)
                           .ok_or_else(|| format_err!("can't compute new name for {}", dest.display()))?;
            dest.set_file_name(name);
        }

        fs::rename(&src, &dest)?;

        let rsp_src = self.reading_state_path(fp);
        if rsp_src.exists() {
            let rsp_dest = other.reading_state_path(fp);
            fs::rename(&rsp_src, &rsp_dest)?;
        }

        let tpp_src = self.thumbnail_preview_path(fp);
        if tpp_src.exists() {
            let tpp_dest = other.thumbnail_preview_path(fp);
            fs::rename(&tpp_src, &tpp_dest)?;
        }

        if other.mode == LibraryMode::Database {
            let info = self.db.shift_remove(&fp)
                           .or_else(||
                               self.reading_states.remove(&fp)
                                   .map(|reader_info| Info {
                                       file: FileInfo {
                                           size: md.len(),
                                           kind: file_kind(&dest).unwrap_or_default(),
                                           .. Default::default()
                                       },
                                       reader: Some(reader_info),
                                       .. Default::default()
                                   })
                           );
            if let Some(mut info) = info {
                let dest_path = dest.strip_prefix(&other.home)?;
                info.file.path = dest_path.to_path_buf();
                other.db.insert(fp, info);
                self.paths.remove(path.as_ref());
                other.paths.insert(dest_path.to_path_buf(), fp);
                self.has_db_changed = true;
                other.has_db_changed = true;
            }
        } else {
            let reader_info = self.reading_states.remove(&fp)
                                  .or_else(|| self.db.shift_remove(&fp)
                                                  .and_then(|info| info.reader));
            if let Some(reader_info) = reader_info {
                other.reading_states.insert(fp, reader_info);
            }
        }

        if self.modified_reading_states.remove(&fp) {
            other.modified_reading_states.insert(fp);
        }

        Ok(())
    }

    pub fn clean_up(&mut self) {
        if self.mode == LibraryMode::Database {
            return;
        }

        let fps = WalkDir::new(&self.home)
                          .min_depth(1).into_iter()
                          .filter_map(|entry| entry.ok())
                          .filter_map(|entry| {
                              if entry.file_type().is_dir() {
                                  None
                              } else {
                                  Some(entry.metadata().unwrap()
                                            .fingerprint(self.fat32_epoch).unwrap())
                              }
                          })
                          .collect::<FxHashSet<Fp>>();

        self.reading_states.retain(|fp, _| {
            if fps.contains(fp) {
                true
            } else {
                println!("Remove reading state for {}.", fp);
                false
            }
        });
        self.modified_reading_states.retain(|fp| fps.contains(fp));

        let reading_states_dir = self.home.join(READING_STATES_DIRNAME);
        let thumbnail_previews_dir = self.home.join(THUMBNAIL_PREVIEWS_DIRNAME);
        for entry in fs::read_dir(&reading_states_dir).unwrap()
                        .chain(fs::read_dir(&thumbnail_previews_dir).unwrap()) {
            if entry.is_err() {
                continue;
            }
            let entry = entry.unwrap();
            if let Some(fp) = entry.path().file_stem()
                                   .and_then(|v| v.to_str())
                                   .and_then(|v| Fp::from_str(v).ok()) {
                if !fps.contains(&fp) {
                    fs::remove_file(entry.path()).ok();
                }
            }
        }
    }

    pub fn sort(&mut self, sort_method: SortMethod, reverse_order: bool) {
        self.sort_method = sort_method;
        self.reverse_order = reverse_order;

        if self.mode == LibraryMode::Filesystem {
            return;
        }

        let sort_fn = sorter(sort_method);

        if reverse_order {
            self.db.sort_by(|_, a, _, b| sort_fn(a, b).reverse());
        } else {
            self.db.sort_by(|_, a, _, b| sort_fn(a, b));
        }
    }

    pub fn apply<F>(&mut self, f: F) where F: Fn(&Path, &mut Info) {
        if self.mode == LibraryMode::Filesystem {
            return;
        }

        for (_, info) in &mut self.db {
            f(&self.home, info);
        }

        self.has_db_changed = true;
    }

    pub fn sync_reader_info<P: AsRef<Path>>(&mut self, path: P, reader: &ReaderInfo) {
        let fp = self.paths.get(path.as_ref()).cloned().unwrap_or_else(|| {
            self.home.join(path.as_ref())
                .metadata().unwrap()
                .fingerprint(self.fat32_epoch).unwrap()
        });
        self.modified_reading_states.insert(fp);
        match self.mode {
            LibraryMode::Database => {
                if let Some(info) = self.db.get_mut(&fp) {
                    info.reader = Some(reader.clone());
                }
            },
            LibraryMode::Filesystem => {
                self.reading_states.insert(fp, reader.clone());
            },
        }
    }

    pub fn thumbnail_preview<P: AsRef<Path>>(&self, path: P) -> PathBuf {
        if path.as_ref().starts_with(THUMBNAIL_PREVIEWS_DIRNAME) {
            self.home.join(path.as_ref())
        } else {
            let fp = self.paths.get(path.as_ref()).cloned().unwrap_or_else(|| {
                self.home.join(path.as_ref())
                    .metadata().unwrap()
                    .fingerprint(self.fat32_epoch).unwrap()
            });
            self.thumbnail_preview_path(fp)
        }
    }

    pub fn set_status<P: AsRef<Path>>(&mut self, path: P, status: SimpleStatus) {
        let fp = self.paths.get(path.as_ref()).cloned().unwrap_or_else(|| {
            self.home.join(path.as_ref())
                .metadata().unwrap()
                .fingerprint(self.fat32_epoch).unwrap()
        });
        if self.mode == LibraryMode::Database {
            match status {
                SimpleStatus::New => {
                    if let Some(info) = self.db.get_mut(&fp) {
                        info.reader = None;
                    }
                    fs::remove_file(self.reading_state_path(fp)).ok();
                    self.modified_reading_states.remove(&fp);
                },
                SimpleStatus::Reading | SimpleStatus::Finished => {
                    if let Some(info) = self.db.get_mut(&fp) {
                        let reader_info = info.reader
                                              .get_or_insert_with(ReaderInfo::default);
                        reader_info.finished = status == SimpleStatus::Finished;
                        self.modified_reading_states.insert(fp);
                    }
                },
            }
        } else {
            match status {
                SimpleStatus::New => {
                    self.reading_states.remove(&fp);
                    fs::remove_file(self.reading_state_path(fp)).ok();
                    self.modified_reading_states.remove(&fp);
                },
                SimpleStatus::Reading | SimpleStatus::Finished => {
                    let reader_info = self.reading_states.entry(fp)
                                          .or_insert_with(ReaderInfo::default);
                    reader_info.finished = status == SimpleStatus::Finished;
                    self.modified_reading_states.insert(fp);
                },
            }
        }
    }

    pub fn reload(&mut self) {
        if self.mode == LibraryMode::Database {
            let path = self.home.join(METADATA_FILENAME);

            match load_json(&path) {
                Err(e) => {
                    eprintln!("Can't reload database: {:#}.", e);
                    return;
                },
                Ok(v) => {
                    self.db = v;
                    self.has_db_changed = false;
                },
            }
        }

        let path = self.home.join(READING_STATES_DIRNAME);

        self.modified_reading_states.clear();
        if self.mode == LibraryMode::Filesystem {
            self.reading_states.clear();
        }

        for entry in fs::read_dir(&path).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if let Some(fp) = path.file_stem().and_then(|v| v.to_str())
                                  .and_then(|v| Fp::from_str(v).ok()) {
                if let Ok(reader_info) = load_json(path).map_err(|e| eprintln!("Can't load reading state: {:#}.", e)) {
                    if self.mode == LibraryMode::Database {
                        if let Some(info) = self.db.get_mut(&fp) {
                            info.reader = Some(reader_info);
                        } else {
                            eprintln!("Unknown fingerprint: {}.", fp);
                        }
                    } else {
                        self.reading_states.insert(fp, reader_info);
                    }
                }
            }
        }

        if self.mode == LibraryMode::Database {
            self.paths = self.db.iter().map(|(fp, info)| (info.file.path.clone(), *fp)).collect();
        }
    }

    pub fn flush(&mut self) {
        for fp in &self.modified_reading_states {
            let reader_info = if self.mode == LibraryMode::Database {
                self.db.get(fp).and_then(|info| info.reader.as_ref())
            } else {
                self.reading_states.get(fp)
            };
            if let Some(reader_info) = reader_info {
                save_json(reader_info, self.reading_state_path(*fp))
                         .map_err(|e| eprintln!("Can't save reading state: {:#}.", e)).ok();
            }
        }

        self.modified_reading_states.clear();

        if self.has_db_changed {
            save_json(&self.db, self.home.join(METADATA_FILENAME))
                     .map_err(|e| eprintln!("Can't save database: {:#}.", e)).ok();
            self.has_db_changed = false;
        }
    }

    pub fn is_empty(&self) -> Option<bool> {
        if self.mode == LibraryMode::Database {
            Some(self.db.is_empty())
        } else {
            None
        }
    }

    fn reading_state_path(&self, fp: Fp) -> PathBuf {
        self.home
            .join(READING_STATES_DIRNAME)
            .join(format!("{}.json", fp))
    }

    fn thumbnail_preview_path(&self, fp: Fp) -> PathBuf {
        self.home
            .join(THUMBNAIL_PREVIEWS_DIRNAME)
            .join(format!("{}.png", fp))
    }
}

#[cfg(test)]
mod scope_tests {
    use super::*;
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            // Parallel tests can observe the same clock tick on macOS.
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let root = std::env::temp_dir().join(format!("caesar-library-{}-{}-{}", std::process::id(),
                Local::now().timestamp_nanos_opt().unwrap(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
            fs::create_dir_all(&root).unwrap(); Self(root)
        }
    }
    impl Drop for Temp { fn drop(&mut self) { fs::remove_dir_all(&self.0).ok(); } }
    fn settings(root: &Path, mode: LibraryMode) -> LibrarySettings {
        LibrarySettings { path: root.into(), content_path: Some("Books".into()), mode, ..Default::default() }
    }
    #[test]
    fn scoped_database_hides_captures_and_keeps_series_numeric_without_moving_history() {
        let root = Temp::new();
        let mut library = Library::from_settings(&settings(&root.0, LibraryMode::Database)).unwrap();
        for (i, number) in ["1.0","10.0","11.0","12.0","13.0","2.0","3.0","4.0","5.0","6.0","7.0","8.0","9.0"].iter().enumerate() {
            let fp = Fp::from_str(&format!("{:016X}",i+1)).unwrap();
            let info = Info { series: "A Series of Unfortunate Events".into(), number: (*number).into(),
                file: FileInfo { path: format!("Books/nested/{}.epub",number).into(), kind:"epub".into(), size:1 }, ..Default::default() };
            library.db.insert(fp,info);
        }
        library.db.insert(Fp::from_str("FFFFFFFFFFFFFFFF").unwrap(),Info {
            file:FileInfo{path:"Sketches/sketch.png".into(),kind:"png".into(),size:1},..Default::default()});
        let history = root.0.join(READING_STATES_DIRNAME).join("preserved");
        fs::write(&history,b"keep history in place").unwrap();
        library.sort(SortMethod::Series,false);
        let (books,dirs) = library.list(&root.0,None,false);
        assert_eq!(books.iter().map(|b|b.number.parse::<f64>().unwrap()).collect::<Vec<_>>(),(1..=13).map(f64::from).collect::<Vec<_>>());
        assert_eq!(dirs,BTreeSet::from([root.0.join("Books")]));
        assert_eq!(library.db.len(),14,"filtering must not erase other indexed files");
        assert_eq!(fs::read(&history).unwrap(),b"keep history in place");
        assert_eq!(library.home,root.0);
    }
    #[test]
    fn import_keeps_unchanged_entries_and_tracks_edits_moves_and_removals() {
        let root = Temp::new();
        let mut library = Library::from_settings(&settings(&root.0, LibraryMode::Database)).unwrap();
        let import = ImportSettings { metadata_kinds: Default::default(),
            allowed_kinds: ["epub".to_string()].into_iter().collect(), ..Default::default() };
        let book = root.0.join("Books/book.epub");
        fs::create_dir_all(book.parent().unwrap()).unwrap();
        fs::write(&book, b"one").unwrap();
        library.import(&import);
        library.db[0].title = "Preserved".into();
        library.flush();
        library.import(&import);
        assert!(!library.has_db_changed);
        fs::write(&book, b"longer").unwrap();
        library.import(&import);
        assert_eq!(library.db[0].file.size, 6);
        let moved = root.0.join("Books/moved.epub");
        fs::rename(book, &moved).unwrap();
        library.import(&import);
        assert_eq!(library.db[0].file.path, Path::new("Books/moved.epub"));
        assert_eq!(library.db[0].title, "Preserved");
        fs::remove_file(moved).unwrap();
        library.import(&import);
        assert!(library.db.is_empty());
    }

    #[test]
    fn scope_applies_to_import_and_filesystem_search_and_cannot_escape_home() {
        let root=Temp::new();
        for (i,name) in ["Books/inside.epub","Books/nested/second.epub","Sketches/sketch.png","Screenshots/capture.png","Notes/note.md","Bookshelf/outside.epub"].iter().enumerate() {
            let path=root.0.join(name);fs::create_dir_all(path.parent().unwrap()).unwrap();fs::write(path,vec![b'x';i+1]).unwrap();
        }
        let mut library=Library::from_settings(&settings(&root.0,LibraryMode::Database)).unwrap();
        let import=ImportSettings{metadata_kinds:Default::default(),allowed_kinds:["epub","png","md"].into_iter().map(String::from).collect(),..Default::default()};
        library.import(&import);
        assert_eq!(library.db.len(),2);
        assert!(library.db.values().all(|b|b.file.path.starts_with("Books")));
        let fs_library=Library::from_settings(&settings(&root.0,LibraryMode::Filesystem)).unwrap();
        let (_,dirs)=fs_library.list(&root.0,None,false);
        assert_eq!(dirs,BTreeSet::from([root.0.join("Books")]));
        assert!(fs_library.list(root.0.join("Sketches"),None,false).0.is_empty());
        assert_eq!(fs_library.list(&root.0,Some(&BookQuery::default()),false).0.len(),2);
        for invalid in ["../Books","/Books"] {
            let mut config=settings(&root.0,LibraryMode::Database);config.content_path=Some(invalid.into());
            assert!(Library::from_settings(&config).is_err());
        }
        assert!(root.0.join("Sketches/sketch.png").exists());
    }
}
