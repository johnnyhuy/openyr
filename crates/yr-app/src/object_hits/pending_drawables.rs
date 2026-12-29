use super::{Submission, HISTORY};
use std::{cell::RefCell, collections::VecDeque, sync::Arc};

#[cfg(target_os = "macos")]
use objc2::{rc::Weak, runtime::ProtocolObject};
#[cfg(target_os = "macos")]
use objc2_metal::MTLDrawable;
#[cfg(target_os = "macos")]
use objc2_quartz_core::CAMetalDrawable;
#[cfg(test)]
use std::{cell::Cell, rc::Rc};

pub(super) enum Drawable {
    #[cfg(target_os = "macos")]
    Metal(Weak<ProtocolObject<dyn CAMetalDrawable>>),
    #[cfg(test)]
    Test(Rc<Cell<Option<f64>>>),
}

impl Drawable {
    fn presented_time(&self) -> Option<f64> {
        match self {
            #[cfg(target_os = "macos")]
            Self::Metal(drawable) => Some(drawable.load()?.presentedTime()),
            #[cfg(test)]
            Self::Test(time) => time.get(),
        }
    }
}

struct Pending {
    identity: usize,
    submission: Submission,
    drawable: Drawable,
    acquired_at: f64,
    has_later_draw: bool,
}

thread_local! {
    // Keep the weak references on the thread that acquires the drawables.
    static PENDING: RefCell<VecDeque<Pending>> = const { RefCell::new(VecDeque::new()) };
}

pub(super) fn acquire(identity: usize, tracked: Option<(Submission, Drawable, f64)>) {
    PENDING.with_borrow_mut(|pending| {
        // An object acquired again belongs to the new submission, even if
        // the new draw has no pick map.
        pending.retain_mut(|entry| {
            if entry.identity == identity {
                return false;
            }
            if let Some((submission, _, _)) = &tracked {
                entry.has_later_draw |= Arc::ptr_eq(&entry.submission.0, &submission.0);
            }
            true
        });
        if let Some((submission, drawable, acquired_at)) = tracked {
            if pending.len() == HISTORY + 1 {
                pending.pop_front();
            }
            pending.push_back(Pending {
                identity,
                submission,
                drawable,
                acquired_at,
                has_later_draw: false,
            });
        }
    });
}

pub(super) fn read_presented_times() {
    PENDING.with_borrow_mut(|pending| {
        pending.retain(|entry| {
            // A callback settles a single draw even if a direct read
            // still returns zero. Only an earlier draw of the same map
            // can improve a timestamp we already have.
            if !entry.has_later_draw && entry.submission.presented_at().is_some() {
                return false;
            }
            let Some(time) = entry.drawable.presented_time() else {
                return false;
            };
            // A recycled drawable can only present this submission
            // after we acquired it.
            if time.is_finite() && time > 0. && time >= entry.acquired_at {
                entry.submission.presented(time);
                return false;
            }
            true
        });
    });
}

pub(super) fn pending_at(submission: &Submission, at: f64) -> bool {
    PENDING.with_borrow(|pending| {
        pending
            .iter()
            .any(|entry| entry.acquired_at <= at && Arc::ptr_eq(&entry.submission.0, &submission.0))
    })
}

#[cfg(test)]
pub(crate) fn test_drawable(identity: usize, submission: Submission) -> Rc<Cell<Option<f64>>> {
    let time = Rc::new(Cell::new(Some(0.)));
    acquire(
        identity,
        Some((submission, Drawable::Test(time.clone()), 1.)),
    );
    time
}

#[cfg(test)]
#[test]
fn a_reacquired_drawable_ignores_its_previous_timestamp() {
    use super::Frame;

    let old = Submission::default();
    let new = Submission::default();
    let time = test_drawable(1, old.clone());
    time.set(Some(1.01));
    acquire(1, Some((new.clone(), Drawable::Test(time.clone()), 1.02)));
    assert!(!pending_at(&old, 1.01));
    assert!(!pending_at(&new, 1.01));
    assert!(pending_at(&new, 1.02));
    let previous = Frame {
        report: Some(old),
        ..Frame::default()
    };
    let current = Frame {
        report: Some(new),
        ..Frame::default()
    };
    read_presented_times();
    assert_eq!(previous.presented_at(), None);
    assert_eq!(current.presented_at(), None);

    time.set(Some(1.03));
    read_presented_times();
    assert_eq!(previous.presented_at(), None);
    assert_eq!(current.presented_at(), Some(1.03));
}
