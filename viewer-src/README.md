# Fast preview viewer

Adapted from [slippi-viewer](https://github.com/gcpreston/slippi-viewer)
(commit 38d054f, 0.1.16), which came out of Frank Borden's
[Slippi Lab](https://github.com/frankborden/slippilab). MIT, see LICENSE.

Changes from upstream:

- a replay-only `<fast-replay>` element whose seeking is driven by the app
- replay parsing in a worker
- character animations load through the app's `mcasset://` protocol, which
  downloads them from upstream (pinned commit) the first time and caches them
- no remote fonts, live streaming or keyboard shortcuts
- the camera follows seeks directly
- cancellation and error handling for loads

Only `clip-viewer.tsx`, `clip-parser.ts` and what they import end up in the
bundle. The rest of the upstream source is kept for reference.

The preview shows recorded positions with close-enough animations, not the
game's exact visuals. Exports always go through Dolphin.

## Building

```
npm ci --ignore-scripts
npm run build
```

This writes `../public/vendor/slippi-viewer`, which is checked in, so the
app builds without this step.
