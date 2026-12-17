use std::fmt;
use std::sync::mpsc::{self, Sender, Receiver};
use fxhash::FxHashMap;
use std::time::{Duration, Instant};
use std::thread;
use crate::unit::mm_to_px;
use crate::input::{DeviceEvent, FingerStatus, ButtonCode, ButtonStatus};
use crate::view::Event;
use crate::device::CURRENT_DEVICE;
use crate::geom::{Point, Vec2, Dir, DiagDir, Axis, nearest_segment_point, elbow};

pub const TAP_JITTER_MM: f32 = 6.0;
pub const HOLD_JITTER_MM: f32 = 1.5;
pub const HOLD_DELAY_SHORT: Duration = Duration::from_millis(666);
pub const HOLD_DELAY_LONG: Duration = Duration::from_millis(1333);

#[derive(Debug, Copy, Clone)]
pub enum GestureEvent {
    Tap(Point),
    MultiTap([Point; 2]),
    Swipe {
        dir: Dir,
        start: Point,
        end: Point,
    },
    SlantedSwipe {
        dir: DiagDir,
        start: Point,
        end: Point,
    },
    MultiSwipe {
        dir: Dir,
        starts: [Point; 2],
        ends: [Point; 2],
    },
    Arrow {
        dir: Dir,
        start: Point,
        end: Point,
    },
    MultiArrow {
        dir: Dir,
        starts: [Point; 2],
        ends: [Point; 2],
    },
    Corner {
        dir: DiagDir,
        start: Point,
        end: Point,
    },
    MultiCorner {
        dir: DiagDir,
        starts: [Point; 2],
        ends: [Point; 2],
    },
    Pinch {
        axis: Axis,
        center: Point,
        factor: f32,
    },
    Spread {
        axis: Axis,
        center: Point,
        factor: f32,
    },
    Rotate {
        center: Point,
        quarter_turns: i8,
        angle: f32,
    },
    Cross(Point),
    Diamond(Point),
    HoldFingerShort(Point, i32),
    HoldFingerLong(Point, i32),
    HoldButtonShort(ButtonCode),
    HoldButtonLong(ButtonCode),
}

impl fmt::Display for GestureEvent {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            GestureEvent::Tap(pt) => write!(f, "Tap {}", pt),
            GestureEvent::MultiTap(pts) => write!(f, "Multitap {} {}", pts[0], pts[1]),
            GestureEvent::Swipe { dir, .. } => write!(f, "Swipe {}", dir),
            GestureEvent::SlantedSwipe { dir, .. } => write!(f, "SlantedSwipe {}", dir),
            GestureEvent::MultiSwipe { dir, .. } => write!(f, "Multiswipe {}", dir),
            GestureEvent::Arrow { dir, .. } => write!(f, "Arrow {}", dir),
            GestureEvent::MultiArrow { dir, .. } => write!(f, "Multiarrow {}", dir),
            GestureEvent::Corner { dir, .. } => write!(f, "Corner {}", dir),
            GestureEvent::MultiCorner { dir, .. } => write!(f, "Multicorner {}", dir),
            GestureEvent::Pinch { axis, center, factor, .. } => write!(f, "Pinch {} {} {:.2}", axis, center, factor),
            GestureEvent::Spread { axis, center, factor, .. } => write!(f, "Spread {} {} {:.2}", axis, center, factor),
            GestureEvent::Rotate { center, quarter_turns, .. } => write!(f, "Rotate {} {}", center, *quarter_turns as i32 * 90),
            GestureEvent::Cross(pt) => write!(f, "Cross {}", pt),
            GestureEvent::Diamond(pt) => write!(f, "Diamond {}", pt),
            GestureEvent::HoldFingerShort(pt, id) => write!(f, "Short-held finger {} {}", id, pt),
            GestureEvent::HoldFingerLong(pt, id) => write!(f, "Long-held finger {} {}", id, pt),
            GestureEvent::HoldButtonShort(code) => write!(f, "Short-held button {:?}", code),
            GestureEvent::HoldButtonLong(code) => write!(f, "Long-held button {:?}", code),
        }
    }
}

#[derive(Debug)]
pub struct TouchState {
    deadline: Option<Instant>,
    held: bool,
    positions: Vec<Point>,
}

pub fn gesture_events(rx: Receiver<DeviceEvent>) -> Receiver<Event> {
    let (ty, ry) = mpsc::channel();
    thread::spawn(move || parse_gesture_events(&rx, &ty));
    ry
}

pub fn parse_gesture_events(rx: &Receiver<DeviceEvent>, ty: &Sender<Event>) {
    let mut ct: FxHashMap<i32, TouchState> = FxHashMap::default();
    let mut buttons: FxHashMap<ButtonCode, (Instant, bool)> = FxHashMap::default();
    let mut sg: Vec<Vec<Point>> = Vec::new();
    let tap_jitter = mm_to_px(TAP_JITTER_MM, CURRENT_DEVICE.dpi);
    let hold_jitter = mm_to_px(HOLD_JITTER_MM, CURRENT_DEVICE.dpi);

    // Keep deadlines on the input thread. Releasing a key or finger cancels
    // its timer immediately, and an idle reader can block indefinitely.
    loop {
        let deadline = ct.values().filter_map(|t| t.deadline)
            .chain(buttons.values().map(|(due,_)| *due)).min();
        let evt = if let Some(due) = deadline {
            let now = Instant::now();
            if now >= due {
                let single = ct.len() == 1 && sg.is_empty();
                for (&id,touch) in &mut ct {
                    let Some(at) = touch.deadline.filter(|at| *at <= now) else { continue };
                    touch.deadline = None;
                    let points = &touch.positions;
                    let start = points[0];
                    if single && (points[points.len()-1] - start).length() < hold_jitter
                              && (points[points.len()/2] - start).length() < hold_jitter {
                        let gesture = if touch.held {
                            GestureEvent::HoldFingerLong(start,id)
                        } else {
                            touch.held = true;
                            touch.deadline = Some(at + (HOLD_DELAY_LONG - HOLD_DELAY_SHORT));
                            GestureEvent::HoldFingerShort(start,id)
                        };
                        ty.send(Event::Gesture(gesture)).ok();
                    }
                }
                buttons.retain(|&code,(at,held)| {
                    if *at > now { return true; }
                    if *held {
                        ty.send(Event::Gesture(GestureEvent::HoldButtonLong(code))).ok();
                        false
                    } else {
                        ty.send(Event::Gesture(GestureEvent::HoldButtonShort(code))).ok();
                        *held = true;
                        *at += HOLD_DELAY_LONG - HOLD_DELAY_SHORT;
                        true
                    }
                });
                continue;
            }
            match rx.recv_timeout(due-now) {
                Ok(evt) => evt,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            let Ok(evt) = rx.recv() else { break };
            evt
        };
        if ty.send(Event::Device(evt)).is_err() { break; }
        match evt {
            DeviceEvent::Finger { status: FingerStatus::Down, position, id, .. } => {
                ct.insert(id, TouchState { deadline: Some(Instant::now()+HOLD_DELAY_SHORT),
                                           held: false, positions: vec![position] });
            },
            DeviceEvent::Finger { status: FingerStatus::Motion, position, id, .. } => {
                if let Some(ref mut ts) = ct.get_mut(&id) {
                    ts.positions.push(position);
                }
            },
            DeviceEvent::Finger { status: FingerStatus::Up, position, id, .. } => {
                if let Some(mut ts) = ct.remove(&id) {
                    if !ts.held {
                        ts.positions.push(position);
                        sg.push(ts.positions);
                    }
                }
                if ct.is_empty() && !sg.is_empty() {
                    let len = sg.len();
                    if len == 1 {
                        ty.send(Event::Gesture(interpret_segment(&sg.pop().unwrap(), tap_jitter))).ok();
                    } else if len == 2 {
                        let ge1 = interpret_segment(&sg.pop().unwrap(), tap_jitter);
                        let ge2 = interpret_segment(&sg.pop().unwrap(), tap_jitter);
                        match (ge1, ge2) {
                            (GestureEvent::Tap(c1), GestureEvent::Tap(c2)) => {
                                ty.send(Event::Gesture(GestureEvent::MultiTap([c1, c2]))).ok();
                            },
                            (GestureEvent::Swipe { dir: d1, start: s1, end: e1, .. },
                             GestureEvent::Swipe { dir: d2, start: s2, end: e2, .. }) if d1 == d2 => {
                                ty.send(Event::Gesture(GestureEvent::MultiSwipe {
                                    dir: d1,
                                    starts: [s1, s2],
                                    ends: [e1, e2],
                                })).ok();
                            },
                            (GestureEvent::Swipe { dir: d1, start: s1, end: e1, .. },
                             GestureEvent::Swipe { dir: d2, start: s2, end: e2, .. }) if d1 == d2.opposite() => {
                                let center = (s1 + s2) / 2;
                                let ds = (s2 - s1).length();
                                let de = (e2 - e1).length();
                                let factor = de / ds;
                                if factor < 1.0 {
                                    ty.send(Event::Gesture(GestureEvent::Pinch {
                                        axis: d1.axis(),
                                        center,
                                        factor,
                                    })).ok();
                                } else {
                                    ty.send(Event::Gesture(GestureEvent::Spread {
                                        axis: d1.axis(),
                                        center,
                                        factor,
                                    })).ok();
                                }
                            },
                            (GestureEvent::SlantedSwipe { dir: d1, start: s1, end: e1, .. },
                             GestureEvent::SlantedSwipe { dir: d2, start: s2, end: e2, .. }) if d1 == d2.opposite() => {
                                let center = (s1 + s2) / 2;
                                let ds = (s2 - s1).length();
                                let de = (e2 - e1).length();
                                let factor = de / ds;
                                if factor < 1.0 {
                                    ty.send(Event::Gesture(GestureEvent::Pinch {
                                        axis: Axis::Diagonal,
                                        center,
                                        factor,
                                    })).ok();
                                } else {
                                    ty.send(Event::Gesture(GestureEvent::Spread {
                                        axis: Axis::Diagonal,
                                        center,
                                        factor,
                                    })).ok();
                                }
                            },
                            (GestureEvent::Arrow { dir: Dir::East, start: s1, end: e1 }, GestureEvent::Arrow { dir: Dir::West, start: s2, end: e2 }) |
                            (GestureEvent::Arrow { dir: Dir::West, start: s2, end: e2 }, GestureEvent::Arrow { dir: Dir::East, start: s1, end: e1 }) if s1.x < s2.x => {
                                ty.send(Event::Gesture(GestureEvent::Cross((s1+e1+s2+e2)/4))).ok();
                            },
                            (GestureEvent::Arrow { dir: Dir::West, start: s1, end: e1 }, GestureEvent::Arrow { dir: Dir::East, start: s2, end: e2 }) |
                            (GestureEvent::Arrow { dir: Dir::East, start: s2, end: e2 }, GestureEvent::Arrow { dir: Dir::West, start: s1, end: e1 }) if s1.x < s2.x => {
                                ty.send(Event::Gesture(GestureEvent::Diamond((s1+e1+s2+e2)/4))).ok();
                            },
                            (GestureEvent::Arrow { dir: d1, start: s1, end: e1 }, GestureEvent::Arrow { dir: d2, start: s2, end: e2 }) if d1 == d2 => {
                                ty.send(Event::Gesture(GestureEvent::MultiArrow {
                                    dir: d1,
                                    starts: [s1, s2],
                                    ends: [e1, e2],
                                })).ok();
                            },
                            (GestureEvent::Corner { dir: d1, start: s1, end: e1 }, GestureEvent::Corner { dir: d2, start: s2, end: e2 }) if d1 == d2 => {
                                ty.send(Event::Gesture(GestureEvent::MultiCorner {
                                    dir: d1,
                                    starts: [s1, s2],
                                    ends: [e1, e2],
                                })).ok();
                            },
                            (GestureEvent::Tap(c), GestureEvent::Swipe { start: s, end: e, .. }) |
                            (GestureEvent::Swipe { start: s, end: e, .. }, GestureEvent::Tap(c)) |
                            (GestureEvent::Tap(c), GestureEvent::Arrow { start: s, end: e, .. }) |
                            (GestureEvent::Arrow { start: s, end: e, .. }, GestureEvent::Tap(c)) |
                            (GestureEvent::Tap(c), GestureEvent::Corner { start: s, end: e, .. }) |
                            (GestureEvent::Corner { start: s, end: e, .. }, GestureEvent::Tap(c)) => {
                                // Angle are positive in the counter clockwise direction.
                                let angle = ((e - c).angle() - (s - c).angle()).to_degrees();
                                let quarter_turns = (angle / 90.0).round() as i8;
                                ty.send(Event::Gesture(GestureEvent::Rotate {
                                    angle,
                                    quarter_turns,
                                    center: c,
                                })).ok();
                            },
                            _ => (),
                        }
                    } else {
                        sg.clear();
                    }
                }
            },
            DeviceEvent::Button { status: ButtonStatus::Pressed, code, .. } => {
                buttons.insert(code, (Instant::now()+HOLD_DELAY_SHORT, false));
            },
            DeviceEvent::Button { status: ButtonStatus::Released, code, .. } => {
                buttons.remove(&code);
            },
            _ => (),
        }
    }
}

fn interpret_segment(sp: &[Point], tap_jitter: f32) -> GestureEvent {
    let a = sp[0];
    let b = sp[sp.len()-1];
    let ab = b - a;
    let d = ab.length();
    if d < tap_jitter {
        GestureEvent::Tap(a)
    } else {
        let p = sp[elbow(sp)];
        let (n, p) = {
            let p: Vec2 = p.into();
            let (n, _) = nearest_segment_point(p, a.into(), b.into());
            (n, p)
        };
        let np = p - n;
        let ds = np.length();
        if ds > d / 5.0 {
            let g = (np.x as f32 / np.y as f32).abs();
            if g < 0.5 || g > 2.0 {
                GestureEvent::Arrow {
                    dir: np.dir(),
                    start: a,
                    end: b,
                }
            } else {
                GestureEvent::Corner {
                    dir: np.diag_dir(),
                    start: a,
                    end: b,
                }
            }
        } else {
            let g = (ab.x as f32 / ab.y as f32).abs();
            if g < 0.5 || g > 2.0 {
                GestureEvent::Swipe {
                    start: a,
                    end: b,
                    dir: ab.dir(),
                }
            } else {
                GestureEvent::SlantedSwipe {
                    start: a,
                    end: b,
                    dir: ab.diag_dir(),
                }
            }
        }
    }
}

#[cfg(test)]
mod hold_tests {
    use super::*;
    #[test]
    fn release_cancels_holds_and_long_press_does_not_tap() {
        let (tx, rx) = mpsc::channel();
        let events = gesture_events(rx);
        let finger = |id, status| DeviceEvent::Finger { id, status, position: Point::new(30,40), time: 0. };
        let send = |event| tx.send(event).unwrap();
        let receive = || events.recv_timeout(Duration::from_secs(3)).unwrap();
        send(finger(0,FingerStatus::Down));
        send(finger(0,FingerStatus::Up));
        receive(); receive();
        assert!(matches!(receive(),Event::Gesture(GestureEvent::Tap(_))));
        for status in [ButtonStatus::Pressed, ButtonStatus::Released] {
            send(DeviceEvent::Button { status, code:ButtonCode::Power, time:0. });
            receive();
        }
        send(finger(1,FingerStatus::Down));
        receive();
        assert!(matches!(receive(),Event::Gesture(GestureEvent::HoldFingerShort(_,1))));
        assert!(matches!(receive(),Event::Gesture(GestureEvent::HoldFingerLong(_,1))));
        send(finger(1,FingerStatus::Up));
        receive();
        drop(tx);
        assert!(events.recv_timeout(Duration::from_secs(1)).is_err());
    }
}
