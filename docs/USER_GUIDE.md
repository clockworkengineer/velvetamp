# VelvetAmp User Guide

## Adding & Playing Music

- **Drag and Drop**: Drop individual audio files (`MP3`, `MP2`, `MP1`, `MPEG`, `FLAC`, `WAV`, `OGG`, `M4A`, `AAC`), entire folders, or `.m3u` / `.m3u8` playlists directly onto the VelvetAmp window.
- **Toolbar Buttons**: Use **`+ Files`** or **`+ Folder`** in the Playlist tab, or **`+ Music Folder`** in the Library tab.
- **Command Line**: Launch directly with files or folders:
  ```sh
  velvetamp path/to/song.mp3 path/to/music_folder
  ```

---

## Persistent Music Library (Windows Media Player–Style)

Switch to the **`📚 Library`** tab (or press `L`) to browse your persistent collection. Everything you add is saved automatically in `library.json` and restores instantly on the next launch.

### Organizing & Drilling Down
Choose an organization mode from the view pills:
- **Artists**: Click any Artist to view their **Albums**, then click an Album to view its **Tracks** sorted by track number.
- **Albums**: Browse all albums directly and click any album to view its tracks.
- **Genres / Years**: Drill down from Genre or Release Year → Albums → Tracks.
- **All Tracks / Favorites / Most Played / Recent**: Flat lists sorted naturally for quick playback.

### Going Back
- Click **`← Back`** at the top-left of the Library panel, press **`Backspace`** or **`Alt+Left`**, or click any segment in the breadcrumb trail (e.g. `Artists › Miles Davis › Kind of Blue`).

### Selecting Items to Add to Playlist
Every **Artist**, **Album**, and **Track** has a checkbox:
1. Check one or more items (or toggle **`Select All`**).
2. Use **`▶ Play Selected (N)`** to play them immediately, **`+ Add Selected (N)`** to append them to the Playlist, or **`+Q (N)`** to queue them to Play Next.
3. Single-row **`▶`**, **`+`**, and **`+Q`** buttons are also available on every row for one-click actions.

### Watched Folders & Live-Progress Rescanning
- Click **`+ Music Folder`** to add a directory to your watched folders.
- Click **`↻ Rescan`** at any time to index newly added files and prune deleted files.
- Scanning runs in the background with a live two-phase progress bar (folder discovery → tag indexing) and a **`Cancel`** button so playback and UI never freeze.
- Open **`Folders (N)`** to review or remove watched folders.

---

## Now Playing Deck, EQ & Audio FX

- **Album Artwork**: Displays embedded tag artwork (or `cover.jpg` / `folder.jpg` / `album.jpg` in the track folder), falling back to a vinyl emblem.
- **Digital Clock**: Click the time readout (`01:23 / 04:10`) to toggle between **Elapsed** and **Remaining** (`-02:47 / 04:10`) time.
- **Interactive Visualizer**: Click anywhere on the visualizer (or press `V`) to cycle between **FFT Spectrum + Peak Hold**, **Mirror Bars**, **Oscilloscope**, and **Dual**.
- **10-Band Graphic Equalizer & FX (`EQ` button or `E`)**:
  - Adjust Preamp and 10 octave-spaced bands (`32 Hz` to `16 kHz`, `±12 dB`) live while playing.
  - Pick from 10 built-in presets (*Flat, Bass Boost, Vocal, Rock, Electronic, Jazz, Classical, Acoustic, Late Night, Club*) or toggle EQ bypass.
  - Fine-tune **Stereo Balance (`L` / `C` / `R`)** and **Playback Speed (`0.5x`–`2.0x`)**.
- **A-B Section Loop (`A-B` button or `A`)**:
  - Press once to mark **Point A**, press again to mark **Point B** (highlighted on the seek bar) to loop that passage, and press a third time to clear.
- **Sleep Timer (`💤` menu)**: Choose `15`, `30`, `45`, `60`, or `90` minutes to automatically pause playback when the countdown reaches zero.

---

## Themes & Mini Window

- **8 Themes (`🎨` menu or `T`)**: *Velvet Midnight*, *Classic Winamp*, *Obsidian Gold*, *Cyber Synth*, *Nordic Frost*, *Ember Vinyl*, *Emerald Studio*, and *Alabaster Light*.
- **Fixed-Size Mini Window (`Mini` / `Full` button or `C`)**:
  - Switches to a compact, non-resizable **`680×272`** mini player (`680×468` if EQ is open) that keeps all deck controls intact.
  - Clicking **`Full`** (or pressing `C`) restores your exact previous full-window size and maximized state.
  - Window size, screen position, maximized state, and Mini mode are saved automatically between launches.

---

## Playlist Power Tools

- **Up Next Queue**: Click `+Q` on any track to play it next without altering playlist order (queued tracks show `Q1`, `Q2`, …; click the `Queue: N ✕` badge to clear).
- **Favorites (`★`)**: Star tracks in either the Playlist or Library — favorites stay synced across both and can be filtered with the toolbar **`★`** button.
- **Sort & Deduplicate**: Use the **`Sort`** menu to sort by Title, Artist, Album, Duration, Format, Track #, Reverse Order, or Remove Duplicates.
- **M3U / M3U8**: Import or export playlists via the **`M3U`** menu.
- **Track Technical Info (`ℹ` button or `I`)**: Inspect full tag metadata, bitrate, sample rate, channel layout, file size, cover art status, and full file path.
