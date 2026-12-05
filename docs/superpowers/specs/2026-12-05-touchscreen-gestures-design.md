# Touchscreen gestures like the touchpad — design

Owner decision, 2026-12-05: the laptop's touchscreen should behave like the
touchpad. Two fingers belong to the app; atlaswm's own gestures start at three.

## Why

Before this change, only the first finger reached the app: a second finger
cancelled the app's touch sequence and started atlaswm's pan + pinch-zoom of
the canvas. Pinch-to-zoom in a browser, a map or a PDF reader could not work.
Two fingers for the app and three or more for the system is the common rule
(GNOME, KDE Plasma), and the touchpad already follows it (FUNC-09, decided
2026-12-04).

## Behaviour

- Every finger goes to the app until the count reaches one that the
  `gestures { }` block claims (never fewer than three). The first finger also
  focuses the window under it, as today.
- When a claimed count is reached, the app's touch sequence is cancelled and
  the gesture starts. It is picked by the number of fingers down, with the
  same counts as the touchpad:
  - `pan-fingers` (3): the canvas follows the fingers;
  - `zoom-fingers` (3): pinching zooms around the fingers' centre;
  - `switch-fingers` (4): the swipe is decided when the fingers lift, as on
    the touchpad (left/right switches plane, up/down opens/closes the
    overview, at least 100 px).
- A finger landing during a gesture re-picks it (fingers land a few ms
  apart, so a four-finger swipe passes through three for an instant). A finger
  lifting never does: the gesture keeps going with the fingers left, and the
  touch stays with atlaswm until every finger is up.
- A count the config doesn't claim stays with the app, unless a gesture
  already started (the app's sequence is gone by then).
- 0 disables a gesture, as on the touchpad. With all three at 0, every touch
  goes to the app.

## Approaches considered

- **Share the touchpad's `gestures { }` counts** (chosen): "behave the same",
  no new config.
- A separate `touch-gestures { }` block: more flexible, but nobody needs
  different counts yet.
- Edge swipes (as GNOME/KDE also do): left out; a later idea.

## Testing

The finger-count decision is a pure function (`gestures::classify_touch`),
unit-tested. The input path can't be driven nested (no safe touch
injection), so the behaviour rides the owner's laptop.
