# Melee Clipper

Save clips of your Slippi games by holding a button combo on your controller.

**Windows only.** There's no Mac or Linux version yet.

![The clip library](docs/library.png)

There's no screen recording. Melee Clipper reads the replay file Slippi is
already writing, so it costs basically nothing while you play. When you hold
your clip buttons, it marks the moment. After the game it renders an MP4 in
the background using Slippi's playback Dolphin, hidden, so it's ready by the
time you're done playing.

## Download

Windows 10 or 11. Grab `MeleeClipper-x.y.z-setup.exe` from the
[latest release](https://github.com/Shonueld/smash-melee-clipper/releases/latest) and run it.
It installs for your user, so no admin prompt.

The first time it opens, a short setup finds your replay folder, playback
Dolphin and Melee ISO from Slippi Launcher, grabs ffmpeg (used to make the
MP4s), and lets you pick and test your clip button.

The app checks for updates when it starts and asks before installing anything.

> **"Windows protected your PC"?** The installer isn't code-signed yet, so
> SmartScreen warns about it the first time. Click **More info**, then
> **Run anyway**. If your browser blocks the download, choose **Keep** in its
> download list. The source and the build are public: every release is built
> by the GitHub Actions workflow in this repo.

## What it does

![Editing a clip](docs/editor.png)

**Three kinds of clip button.** Use any of them, each on its own buttons:

- **Timed:** the last N seconds before you pressed it (20 by default).
- **Combo:** the combo you just landed. It ends once your opponent is out of
  hitstun for 45 frames, the same rule Slippi uses for its combo stats.
- **Conversion:** the whole punish after you win neutral, through juggles,
  edgeguards and tech chases. It ends once they're back on the ground and
  able to act.

Combo and conversion clips start a second before the first hit. Both have
filters (minimum moves and damage, must kill, your character, move sequence,
no chain grabs, no wobbles and so on), and by default everything counts. Set
either one to **Auto** instead of a button and every combo or conversion that
passes your filters is clipped when the game ends.

![Combo clip settings](docs/settings.png)

**Game-ending combo?** Slippi stops writing the replay at GAME!, so hold your
button during the next game's countdown and you get the end of the last game.
The Games tab also lets you clip any moment of anything you played in the
last day.

**Named for you:** clips get titles like "Falco vs Marth, 4-hit combo, 62%,
kill", and the library filters by character, stage, opponent (name or
connect code) and kills. The thumbnail is the last hit of the combo.

**Suggestions:** after each game, kills and big combos you didn't clip show
up at the top of the library. Keep them or dismiss them; nothing renders
until you keep one.

**Editing:** trim on a timeline that shows percent and stock losses, remove
the music (sound effects stay), and preview instantly in a lightweight replay
viewer. Trims inside what's already rendered just cut the MP4, no re-render.
Keyboard: Space plays, arrow keys step a frame (Shift for a second), I and O
set the start and end at the playhead, Esc goes back.

**Export for:** X, Discord (under 10 MB) or YouTube Shorts / TikTok
(vertical 1080×1920, with the full game in the middle over a blurred fill).

**Combo videos:** pick clips, put them in order, render one video.

**Sharing:** post to a Discord channel through a webhook (auto-compressed
under 10 MB), drag a clip into an X post, copy it, or show it in Explorer.

Closing the window leaves it running in the tray, where it uses a few MB.
Right-click the tray icon to quit.

## Problems

Settings → App → **Open logs** shows the log file. Attach it to an
[issue](https://github.com/Shonueld/smash-melee-clipper/issues). If the app ever
crashes, it offers to open an issue with the details next time it starts.
Nothing is sent unless you choose to.

Render problems are written to `render.log` in your library folder
(`Documents\Melee Clipper` by default).

## Building

You need Node 22 and Rust.

```
npm install
npm run tauri dev       # run it
npm test                # Rust tests
npm run tauri build     # installer (on Windows)
```

`preview/` is a browser-only version of the UI with a fake backend, handy
for UI work: `npx vite`, then open `/preview/index.html`.

The GitHub Actions workflow builds and tests on Windows for every push. Run
it by hand from the Actions tab to publish the version in `package.json` as a
release. Release notes come from `release-notes/vX.Y.Z.md` if it exists.

### Code map

- `src-tauri/src/slp.rs`: streaming `.slp` reader (works on live, growing files)
- `src-tauri/src/combo.rs`: clip buttons, combo/conversion finding, filters
- `src-tauri/src/watcher.rs`: follows the replay folder and turns presses into clips
- `src-tauri/src/library.rs`: the clip library
- `src-tauri/src/dolphin.rs`: playback Dolphin, Gecko codes, frame dumps
- `src-tauri/src/media.rs`: ffmpeg encoding, cutting, joining, thumbnails
- `src-tauri/src/update.rs`, `applog.rs`: updates, logs and crash reports
- `src/`: the React UI
- `viewer-src/`: source for the fast preview (`public/vendor/slippi-viewer`)

## Credits

- [slippi-js](https://github.com/project-slippi/slippi-js): the combo and
  conversion rules are a Rust rewrite of its stats code (LGPL-3.0).
- [Project Clippi](https://github.com/vinceau/project-clippi) /
  [slp-realtime](https://github.com/vinceau/slp-realtime) by Vince Au: the
  combo filters (MIT).
- [slippi-viewer](https://github.com/gcpreston/slippi-viewer) by gcpreston,
  from Frank Borden's [Slippi Lab](https://github.com/frankborden/slippilab):
  the fast preview (MIT).
- [Project Slippi](https://slippi.gg), which makes all of this possible.

Licenses are in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md). Melee
Clipper itself is [MIT](LICENSE).

Not affiliated with Nintendo or Project Slippi.
