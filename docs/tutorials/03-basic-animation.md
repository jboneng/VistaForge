# 3. Basic animation

Your scene from [tutorial 2](02-first-render.md) comes to life: the chrome ball rolls round the
plinth on a circular path while the camera slowly moves in.

![The finished animation](images/03-result.webp)

You'll use the timeline, keys, a motion path and Render Animation.

## 1. Open the timeline

Choose **Animation > Timeline**. A strip appears under the document:

![The timeline](images/03-timeline.webp)

* the **transport** buttons go to the start, a frame back, play / pause, a frame on, the end;
* the **ruler** shows the seconds; the red line is the moment you see. Drag it to scrub;
* the rows hold **keys** for the selected objects, the camera and the sky;
* **Key**, **Auto-key**, **Settings** (length, frames per second, wind for clouds, rolling
  waves), **Paths...**, **Loop...** and **Render Animation...**.

In **Settings**, set the length to **5 seconds** at **24** frames a second.

> **Tip:** **Detach** at the strip's right end opens the timeline in a window of its own, with
> more room and more tools: see [tutorial 9](09-timeline-window.md).

## 2. Keys: move the camera in

A key remembers where something is at a moment. Between keys, Vista Forge moves it smoothly.
With **Auto-key** on (it is at first), changing something at a later moment makes a key there,
and one at the start with how it was.

1. Drag the red line to **5 s**.
2. Move the camera closer with the crosses or the trackball (in the Camera view).
3. Two keys appear in the **Camera** row: the camera now glides in over five seconds.

Press **Space** to play it in the wireframe. Click a key to go to it, drag it to change when it
happens, right-click it to make the stretch to the next key a **straight line at an even speed**
or to delete it.

## 3. A motion path: roll the ball round the plinth

Keys are fine for a few moves; for a smooth journey, draw a path and put things on it. Choose
**Animation > Path Lab...** (or **Paths...** on the timeline):

![The Path Lab](images/03-pathlab.webp)

1. Select the plinth, then choose **Shape ▾ > Circle**: a circle is made round it. (You can
   also start with **New** and click points in the Lab's views.)
2. Drag the points in the top, front and side views to reshape it; curved points make smooth
   bends, corner points sharp ones.
3. Select the ball and click **Put selected on path**. Set **Starts at frame** to 0 and **Ends
   at frame** to the last frame (or give it a **Speed** instead), and choose **Turn with the
   path** so it turns along the way.

Paths show in the wireframe in their own colour, with arrows the way riders travel. The
Director's view shows the whole set, the ball on its path and the camera's own path in blue:

![The path and the camera's path in the Director's view](images/03-director.webp)

> **Tip:** drag a path by its line to move all of it, or use the red, green and blue arrows of
> its move handle to move it along one axis.

## 4. Render the animation

Click **Render Animation...** on the timeline:

![Render Animation](images/03-render-window.webp)

Pick a folder and a name. Vista Forge renders every frame as a PNG picture, and also makes an
animated **GIF** and an **MP4** video (the video needs ffmpeg installed). The frames use the
render settings: anti-aliasing, soft shadows, motion blur and so on.

A stopped render carries on where it stopped when you start it again, so a long render can be
done over several sittings. When it's finished, **Open folder** takes you to the video.

## What's next

Animation is more than movement: in [tutorial 4](04-animating-looks.md) you animate colours,
glows, the sky and pictures, and make seamless loops.
