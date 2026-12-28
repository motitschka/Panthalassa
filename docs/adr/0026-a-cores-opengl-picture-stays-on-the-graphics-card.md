# A Core's OpenGL picture stays on the graphics card

A Core that draws with OpenGL has a context of its own that shares nothing with the renderer's, so nothing it does can disturb the menus. Until now its every frame was therefore read back into memory and uploaded again. That took half of a GameCube frame at twice its resolution (3.4 of 7.0 ms on the owner's computer), most of it spent waiting for the graphics card.

Now each frame is copied, on the graphics card, into a texture that the renderer gets as an `EGLImage` (`libretro::SharedPicture`, `session::egl`). The contexts still share nothing else. A shared context was the other way: it works without EGL too, but a Core that uses texture numbers it never asked for would draw over the menus' textures, and whatever a Core forgets to delete would stay until Panthalassa quits.

The pixels are read back only when something asks for them (`Core::frame`): the N64 border check four times a second, a Save State's thumbnail, the paused picture.

Frames are still read back, as before, where the picture can't be handed over:

- on PPSSPP, whose context comes from GLX (`session::glx`);
- when SDL runs on X11, where it uses GLX;
- with a driver that isn't Mesa's. Mesa puts the work of two contexts that use one texture in turn in order by itself; other drivers may need fences for that, and there was none to try it on.
