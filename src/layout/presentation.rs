//! Window arrangement policy.
//!
//! A workspace always owns its tiles, focus and MRU state; its `TilingMode`
//! decides the column algorithm. An arrangement is the policy layered on top
//! that decides what the user sees and which parts of the screen accept input:
//!
//! - [`Arrangement::Tiling`] presents every tile.
//! - [`Arrangement::StageManager`] keeps one window on stage and collects the
//!   rest into the rail.
//!
//! Keeping this in one policy avoids arrangement-specific branches in input
//! hit testing and scene filtering. In particular, a collected window is not
//! on screen, so its former rectangle must not eat pointer input; the desktop
//! visible underneath is what the user expects to click.
//!
//! New arrangements extend [`Arrangement`] and the methods on
//! [`WindowPolicy`], then build their policy in
//! [`Layout::active_arrangement`](super::Layout::active_arrangement). Input
//! code asks the policy instead of checking configuration flags directly.

use clarion_ipc::TilingMode;

/// How a workspace presents its windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Arrangement {
    /// The workspace's tiling mode owns the screen.
    #[default]
    Tiling,
    /// One window owns the stage; the rest wait in the rail.
    StageManager,
}

/// The active arrangement plus the tiling algorithm that backs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowPolicy {
    /// What the user sees: tiling or Stage Manager.
    pub arrangement: Arrangement,
    /// The workspace's tiling algorithm, used when `arrangement` is tiling
    /// and kept available so the policy describes the whole layout choice.
    pub tiling: TilingMode,
}

impl WindowPolicy {
    /// Whether this arrangement hides windows from the ordinary composition.
    pub fn collects_hidden_windows(self) -> bool {
        matches!(self.arrangement, Arrangement::StageManager)
    }

    /// Whether the former rectangles of hidden windows should keep consuming
    /// pointer input.
    ///
    /// Both built-in arrangements leave the desktop visible where a hidden
    /// window used to be. The desktop is what the user sees, so it must stay
    /// interactive. An arrangement that paints its own opaque placeholder can
    /// override this.
    pub fn hidden_rects_consume_input(self) -> bool {
        match self.arrangement {
            Arrangement::Tiling | Arrangement::StageManager => false,
        }
    }

    /// Whether the desktop layer may receive pointer input outside visible
    /// windows. Full-screen arrangements that own all input return `false`.
    pub fn desktop_accepts_input(self) -> bool {
        match self.arrangement {
            Arrangement::Tiling | Arrangement::StageManager => true,
        }
    }
}
