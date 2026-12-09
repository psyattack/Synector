//! The toast stack: short-lived confirmations and failures at the bottom of the window.
//!
//! A toast is born with [`ToastStack::set`], stays fully readable for [`TOAST_LIFETIME`] and then
//! starts its exit. The view renders the stack every frame and reports hover and clicks back; the
//! countdown lives here, so it can be paused by hovering and tested without a GUI context.

use std::time::{Duration, Instant};

/// How many toasts the stack shows at once. A burst beyond this drops the oldest one, so a run of
/// failures keeps the latest three readable instead of flashing past.
pub(crate) const MAX_TOASTS: usize = 3;

/// How long a toast stays fully on screen before its exit starts.
pub(crate) const TOAST_LIFETIME: Duration = Duration::from_secs(3);

/// One toast: its text, when it appeared, when it is due to leave and, once it starts leaving,
/// when that happened.
pub(crate) struct Toast {
    id: u64,
    message: String,
    shown_at: Instant,
    /// The instant the toast outlives its on-screen time. Hovering pushes it forward, which is
    /// what pauses the countdown; the reveal keeps running from `shown_at`.
    expires_at: Instant,
    hide_started_at: Option<Instant>,
}

impl Toast {
    /// Stable identity for egui ids and the view's responses.
    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    pub(crate) fn message(&self) -> &str {
        &self.message
    }

    /// Time since the toast appeared, for the reveal curve.
    pub(crate) fn elapsed(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.shown_at)
    }

    /// Whether the toast has outlived its on-screen time.
    fn expired(&self, now: Instant) -> bool {
        now >= self.expires_at
    }

    /// Time since the exit started, or `None` while the toast is fully shown.
    pub(crate) fn hide_elapsed(&self, now: Instant) -> Option<Duration> {
        self.hide_started_at
            .map(|started| now.saturating_duration_since(started))
    }
}

/// The bounded list of toasts on screen, oldest first: the newest toast sits closest to the
/// window bottom.
#[derive(Default)]
pub(crate) struct ToastStack {
    items: Vec<Toast>,
    next_id: u64,
}

impl ToastStack {
    /// Shows `message`. The same text as the newest toast restarts that toast instead of stacking
    /// a duplicate, and a message beyond [`MAX_TOASTS`] drops the oldest.
    pub(crate) fn set(&mut self, message: impl Into<String>, now: Instant) {
        let message = message.into();
        if let Some(last) = self.items.last_mut() {
            if last.message == message {
                // The same message coming back is one notification, not two: revive a toast that
                // had already started leaving instead of stacking an identical pill above it.
                last.shown_at = now;
                last.expires_at = now + TOAST_LIFETIME;
                last.hide_started_at = None;
                return;
            }
        }
        self.next_id += 1;
        self.items.push(Toast {
            id: self.next_id,
            message,
            shown_at: now,
            expires_at: now + TOAST_LIFETIME,
            hide_started_at: None,
        });
        if self.items.len() > MAX_TOASTS {
            self.items.remove(0);
        }
    }

    /// Starts the exit of the toast `id`; a second call is a no-op, so a click and the auto-hide
    /// cannot restart the animation.
    pub(crate) fn begin_hide(&mut self, id: u64, now: Instant) {
        if let Some(toast) = self.items.iter_mut().find(|toast| toast.id == id) {
            toast.hide_started_at.get_or_insert(now);
        }
    }

    /// Starts the exit of every toast that has outlived [`TOAST_LIFETIME`]. A hovered stack holds
    /// all of its countdowns, so `paused` keeps every toast on screen.
    pub(crate) fn expire(&mut self, now: Instant, paused: bool) {
        if paused {
            return;
        }
        for toast in &mut self.items {
            if toast.hide_started_at.is_none() && toast.expired(now) {
                toast.hide_started_at = Some(now);
            }
        }
    }

    /// Pauses the countdown of every toast on screen by pushing its deadline forward. The reveal
    /// keeps running: only the time on screen is extended.
    pub(crate) fn pause(&mut self, dt: Duration) {
        for toast in &mut self.items {
            if toast.hide_started_at.is_none() {
                toast.expires_at += dt;
            }
        }
    }

    /// Drops the toasts whose exit has finished. Returns whether the stack changed.
    pub(crate) fn remove_finished(&mut self, now: Instant, exit: Duration) -> bool {
        let before = self.items.len();
        self.items.retain(|toast| {
            toast
                .hide_elapsed(now)
                .is_none_or(|elapsed| elapsed < exit)
        });
        self.items.len() != before
    }

    pub(crate) fn visible(&self) -> &[Toast] {
        &self.items
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The stack size, for the state tests that assert the cap and the deduplication.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }

    /// The newest message, for the state tests that assert what the user is told.
    #[cfg(test)]
    pub(crate) fn last_message(&self) -> Option<&str> {
        self.items.last().map(Toast::message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A baseline instant; every test advances it explicitly instead of sleeping.
    fn start() -> Instant {
        Instant::now()
    }

    fn millis(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn the_stack_keeps_the_three_newest_messages() {
        let t0 = start();
        let mut stack = ToastStack::default();
        for (index, message) in ["one", "two", "three", "four"].iter().enumerate() {
            stack.set(*message, t0 + millis(index as u64 * 100));
        }

        let messages: Vec<&str> = stack.visible().iter().map(Toast::message).collect();
        assert_eq!(
            messages,
            ["two", "three", "four"],
            "the oldest toast is dropped beyond the cap"
        );
        assert_eq!(stack.len(), MAX_TOASTS);
    }

    #[test]
    fn repeating_the_newest_message_restarts_it() {
        let t0 = start();
        let mut stack = ToastStack::default();
        stack.set("saved", t0);
        stack.set("other", t0 + millis(100));
        let restarted_at = t0 + millis(500);

        stack.set("other", restarted_at);

        assert_eq!(stack.len(), 2, "the repeat must not stack a duplicate");
        let newest = stack.visible().last().expect("the newest toast");
        assert_eq!(
            newest.elapsed(restarted_at),
            Duration::ZERO,
            "the repeat restarts the countdown"
        );
    }

    #[test]
    fn repeating_a_leaving_message_revives_it() {
        let t0 = start();
        let mut stack = ToastStack::default();
        stack.set("failed", t0);
        let id = stack.visible()[0].id();
        stack.begin_hide(id, t0 + millis(3000));

        let revived_at = t0 + millis(3050);
        stack.set("failed", revived_at);

        assert_eq!(stack.len(), 1, "the leaving toast is revived, not duplicated");
        assert_eq!(
            stack.visible()[0].hide_elapsed(revived_at),
            None,
            "reviving clears the exit in progress"
        );
    }

    #[test]
    fn pausing_holds_the_whole_stack() {
        let t0 = start();
        let mut stack = ToastStack::default();
        stack.set("older", t0);
        stack.set("newer", t0);
        stack.pause(millis(3500));

        let paused = t0 + millis(7000);
        stack.expire(paused, true);
        assert!(
            stack
                .visible()
                .iter()
                .all(|toast| toast.hide_elapsed(paused).is_none()),
            "a hovered stack holds every countdown"
        );

        let before_deadline = t0 + millis(6300);
        stack.expire(before_deadline, false);
        assert!(
            stack
                .visible()
                .iter()
                .all(|toast| toast.hide_elapsed(before_deadline).is_none()),
            "the pause moved every deadline forward"
        );

        let deadline = t0 + millis(6500);
        stack.expire(deadline, false);
        assert!(
            stack
                .visible()
                .iter()
                .all(|toast| toast.hide_elapsed(deadline).is_some()),
            "leaving the stack lets the expired toasts go"
        );
    }

    #[test]
    fn pausing_extends_the_lifetime_without_rewinding_the_reveal() {
        let t0 = start();
        let mut stack = ToastStack::default();
        stack.set("saved", t0);

        stack.pause(millis(1000));

        let hovered_for = t0 + millis(1000);
        assert_eq!(
            stack.visible()[0].elapsed(hovered_for),
            millis(1000),
            "the rise keeps running under the pointer instead of freezing mid-way"
        );
        stack.expire(t0 + millis(3900), false);
        assert!(
            stack.visible()[0].hide_elapsed(t0 + millis(3900)).is_none(),
            "the pause bought the toast another second on screen"
        );
        stack.expire(t0 + millis(4000), false);
        assert!(
            stack.visible()[0].hide_elapsed(t0 + millis(4000)).is_some(),
            "the pushed deadline is still a deadline"
        );
    }

    #[test]
    fn expiry_starts_the_exit_once_and_removes_after_it() {
        let t0 = start();
        let mut stack = ToastStack::default();
        stack.set("saved", t0);
        let exit = millis(200);

        stack.expire(t0 + millis(2999), false);
        assert!(
            stack.visible()[0].hide_elapsed(t0 + millis(2999)).is_none(),
            "a toast younger than the lifetime keeps showing"
        );

        stack.expire(t0 + millis(3000), false);
        stack.expire(t0 + millis(3500), false);
        assert_eq!(
            stack.visible()[0].hide_elapsed(t0 + millis(3500)),
            Some(millis(500)),
            "a second expiry must not restart the exit"
        );

        assert!(!stack.remove_finished(t0 + millis(3100), exit));
        assert!(stack.remove_finished(t0 + millis(3200), exit));
        assert!(stack.is_empty());
    }
}
