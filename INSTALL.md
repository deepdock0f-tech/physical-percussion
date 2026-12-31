# Installing Physical Percussion

The plug-in is free and is **not signed or notarised with an Apple Developer ID** (that costs a
yearly fee). macOS therefore treats it as "from an unidentified developer" and asks you to
confirm it once. The steps below do that. They only affect this plug-in.

Requires macOS on Apple Silicon (M1 or later).

## A. With the installer script (recommended)

1. Download `Physical-Percussion-v0.2.0.zip` from [Releases](https://github.com/deepdock0f-tech/physical-percussion/releases) and double-click it to unzip.
   You get a folder with `Physical Percussion.vst3` and `install.command`.
2. **Right-click** (or Control-click) `install.command` and choose **Open**, then **Open** again
   in the dialog. (A plain double-click is refused the first time because the script is not signed.)
   - On macOS 15 (Sequoia) and later the dialog may only offer *Done*. Then open
     **System Settings → Privacy & Security**, scroll down to the message about
     `install.command`, click **Open Anyway**, and run it again.
3. A Terminal window opens. The script
   - removes the "downloaded from the internet" mark (quarantine) from the plug-in,
   - copies it to `~/Library/Audio/Plug-Ins/VST3/` (replacing an older copy of this plug-in only),
   - gives it a local ad-hoc signature for your Mac.
4. Restart your DAW. In REAPER: *Options → Preferences → Plug-ins → VST → Re-scan*.

## B. By hand in Terminal

If you prefer not to run a script, open Terminal in the unzipped folder and run:

```sh
mkdir -p ~/Library/Audio/Plug-Ins/VST3
ditto "Physical Percussion.vst3" ~/Library/Audio/Plug-Ins/VST3/"Physical Percussion.vst3"
xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/VST3/"Physical Percussion.vst3"
codesign --force --deep -s - ~/Library/Audio/Plug-Ins/VST3/"Physical Percussion.vst3"
```

What these do: create the plug-in folder, copy the plug-in, remove the quarantine mark, and
sign it locally. Nothing outside that one plug-in is changed. You do **not** need to turn off
Gatekeeper or run anything with `sudo`.

## C. Build from source

1. Install the Xcode command line tools: `xcode-select --install`
2. Install Rust 1.88 or newer:
   `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`
3. In the source folder, double-click `build_and_install.command`
   (right-click → Open the first time), or run
   ```sh
   cargo xtask bundle phys_percussion --release
   mkdir -p ~/Library/Audio/Plug-Ins/VST3
   ditto "target/bundled/Physical Percussion.vst3" ~/Library/Audio/Plug-Ins/VST3/"Physical Percussion.vst3"
   codesign --force --deep -s - ~/Library/Audio/Plug-Ins/VST3/"Physical Percussion.vst3"
   ```

## Updating and removing

- **Update:** install the new version the same way and restart your DAW. Settings saved in your
  projects load as before.
- **Remove:** delete `~/Library/Audio/Plug-Ins/VST3/Physical Percussion.vst3`.

## Troubleshooting

| Problem | What to try |
|---|---|
| "install.command can't be opened" | Use right-click → Open, or *Open Anyway* in Privacy & Security (step A2), or method B |
| Not listed in the DAW | Is the file in `~/Library/Audio/Plug-Ins/VST3/` (your user Library, not `/Library`)? Re-scan, restart the DAW |
| Listed but fails to load | Run the `xattr` and `codesign` lines of method B, then re-scan |
| "damaged and can't be opened" | Same: the quarantine mark is still on it. Run the `xattr` line of method B |
| Intel Mac | Not supported (the build is Apple Silicon only) |
