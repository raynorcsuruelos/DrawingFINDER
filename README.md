# Drawing Finder (Tauri 2)

## Build on GitHub (nothing to install)
1. Create a repository and upload the contents of this folder, including `.github`.
2. Open Actions > build. Run it if it has not started.
3. Download `windows-installer` and `android-apk` from the finished run.

## Build Windows locally
Install Rust, Node.js and the Microsoft C++ Build Tools, then:
`npm install`, `npx tauri icon icon.png`, `npx tauri build`

## Notes
- PDFs open in the device's default PDF app.
- The APK is a debug build for arm64 phones. Each CI run may sign it with a new key, so uninstall the old one before updating. Use a release keystore for real distribution.
- The Windows installer is unsigned, so SmartScreen may warn.
