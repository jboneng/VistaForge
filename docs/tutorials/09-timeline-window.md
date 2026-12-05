# 9. The timeline in its own window

The timeline strip under the document is handy, but a long animation with many moving things
needs room. Detach the timeline into a window of its own, put it on a second monitor if you
have one, and you get a bigger timeline with more tools:

* every animated thing at once, each opening into its animated values;
* a ruler you can zoom into, down to single frames;
* a **work range** to play and render just part of the animation;
* picking, moving, copying and pasting **many keys at once**;
* **curves**: every number a key holds, drawn over time, to change by dragging.

This tutorial uses the scene from [tutorial 4](04-animating-looks.md), with its glowing neon
ring, bobbing chrome sphere, scrolling grid and breathing sky. Any scene with keys will do.

## 1. Detach the timeline

Open the timeline (**Animation > Timeline**) and click **Detach** at its right end:

![The Detach button on the timeline strip](images/09-strip.webp)

The strip leaves the main window and opens in a window of its own. Drag it wherever you like:
under the document, beside it, or onto another monitor. Make it as big as you want; the
longer it is, the more room each second gets.

To put it back, click **Reattach** in the window, untick **Animation > Timeline in its own
window**, or just close the window. Vista Forge remembers your choice: the next time you
open the timeline, even after restarting, it opens in its own window, where you left it.

> **Tip:** the playback keys work in whichever window you are in: **Space** plays and pauses,
> the **arrow keys** step a frame, **Home** and **End** jump to the start and end, and **Ctrl+Z**
> undoes.

## 2. A tour of the window

![The detached timeline](images/09-window.webp)

* **Along the top**: the play buttons, the frame you are on, the same **Key**, **Auto-key**,
  **Settings**, **Paths...**, **Loop...** and **Render Animation...** as the strip, then
  **Dope sheet** and **Curves** (the two ways to see keys), **Fit**, how the ruler counts time,
  and **Reattach**.
* **On the left**: a row for everything that has keys.
* **On the right**: the ruler and the keys, one row each.
* **Along the bottom**: a line that says what is picked, or how to use what you are looking at.

## 3. Every animated thing at once

The strip shows the keys of the *selected* objects. The window shows **every object with keys**,
the **camera** and the **sky**, whatever is selected. Click the small arrow before a name to
open it into a row per animated value: the neon ring opens into **Glow**, the sphere into
**Place, turn and size**, the sky into **Horizon**.

* Clicking a row's name selects that object in the scene (Shift-click adds it to the
  selection). Selected objects' rows are tinted red.
* Type in **Find** to show only rows whose name matches, such as "glow" or "sky".
* Tick **Selected** to show only the selected objects.

A key on an object's own row stands for all its keys at that moment: moving or deleting it
moves or deletes every value keyed there.

## 4. Zoom in on time

Hold **Ctrl** and turn the mouse wheel over the keys to zoom in and out of time around the
mouse; over the ruler, the wheel alone does it. **Shift+wheel** scrolls along time, and the
**middle mouse button** drags the view. **Fit** (or the **F** key, or double-clicking the
ruler) shows the whole animation again.

As you zoom in, the ruler steps down from seconds to single frames. The menu beside **Fit**
counts in **Seconds**, **Frames** or **Time code** (minutes:seconds:frames):

![Zoomed in, counting frames, with a work range](images/09-zoom.webp)

## 5. A work range

Working on one part of a long animation? Mark it:

1. Go to where the part starts and press **I**.
2. Go to where it ends and press **O**.

A blue bar on the ruler shows the range, and the rest is shaded. Now **Space** plays just that
part, over and over, and **Render Animation...** offers just those frames. Drag either end of
the blue bar to adjust it; right-click the ruler for the same commands; click **✕** beside the
range's read-out in the top bar to clear it.

## 6. Many keys at once

In the **Dope sheet**, keys can be picked and changed together:

* **Click** a key to pick it. **Shift** or **Ctrl** with a click adds keys or takes them away.
* **Drag on an empty part** of the rows to draw a box: every key inside it is picked.
* **Ctrl+A** picks every key shown.

![The neon ring's glow keys picked and copied](images/09-picked.webp)

With keys picked:

* **Drag** any of them to move them all, by whole frames.
* **Delete** removes them.
* **Ctrl+C** copies them, and **Ctrl+V** pastes them at the red line, keeping their spacing.
  Click another object's name first, and keys copied from one object are pasted onto that
  object instead: a quick way to give a second object the same moves.
* **Right-click** one of them for **Smooth curve to the next key** or **Straight line, even
  speed, to the next key**, copy, paste and delete, for all of them at once.

Try it: draw a box round the second half of the neon ring's **Glow** keys, press **Ctrl+C**,
go to the start and press **Ctrl+V**. The first half of the glow now repeats the second.
**Ctrl+Z** takes it back in one step.

## 7. Curves

Click **Curves** in the top bar. Each number a key holds is now drawn as a line over time,
exactly as it plays: a position's x, y and z, a turn, the red, green and blue of a colour, the
field of view of the camera.

Open the chrome sphere in the list and untick every number except **Place y**, its height. Its
bob up and down shows as a wave:

![The chrome sphere's height as a curve, one key picked](images/09-curves.webp)

* **Drag a key up or down** to change the value it holds, **sideways** to move it in time.
  Hold **Shift** to keep to one direction.
* Click a key and its exact value shows in the bottom line: type a new one there.
* Pick several keys (Ctrl-click or a box) to move them together.
* The **mouse wheel** zooms the values; **Fit** shows everything again.

Each number has its colour: x, y and z are red, green and blue, with turns a shade darker and
sizes darker still. Curves of the camera or the sky work the same way.

> **Tip:** the curves show what renders. A key set to a straight line shows a straight
> stretch to the next key, and a smooth key a curve; try right-clicking a key in the Dope
> sheet, then look at it here.

## Keys at a glance

| Key | In the timeline window |
|---|---|
| Space | play / pause |
| ← → | a frame back / on |
| Home / End | the start / end (of the work range, when there is one) |
| I / O | the work range starts / ends here |
| F | show the whole animation (and every value, on the curves) |
| Ctrl+A | pick every key shown |
| Ctrl+C / Ctrl+V | copy the picked keys / paste them at the red line |
| Delete | delete the picked keys |
| Esc | pick nothing |
| Ctrl+Z / Ctrl+Y | undo / redo |
| Ctrl+wheel, Shift+wheel | zoom time, scroll along it |

## What's next

Back to building: make a whole landscape in [tutorial 5](05-landscapes.md), or render your
animation at its best in [tutorial 7](07-rendering-quality.md) and [tutorial 13](13-advanced-rendering.md).
