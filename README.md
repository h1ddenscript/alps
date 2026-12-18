# ALPS

> Awesome Label Printing Software

![App](assets/app.png)

got claude to make a label printer app cuz the iposg one hard to customize

## Install

### On a PC without Rust (e.g. the 32-bit till)

On a PC with Rust, run `.\package.ps1`. It builds ALPS for 32-bit and 64-bit Windows into `dist\ALPS.zip`. Copy that zip to the till, unzip it, and double-click `install.cmd`. The installer picks the build that matches the PC.

The PC needs Windows 10 or later, and the Brother b-PAC3 Client Component with the same bitness as Windows (32-bit b-PAC on 32-bit Windows).

### From this folder

Double-click `install.cmd`, or run:

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

It installs, for the current user (no admin needed):

- ALPS to `%LOCALAPPDATA%\Programs\ALPS`, with a Start menu shortcut (it runs `cargo build --release` first if there's no built `alps.exe`)
- The fonts in `assets/fonts`: JetBrains Mono for the app, and Fellix Medium/ExtraBold for the label templates
- An empty iPOSG login file at `%USERPROFILE%\.alps\iposg.json`. Fill in `email`, `password`, `shop_id` and `shop_password` to use barcode lookup.

It also warns if Brother b-PAC3 (needed to preview and print labels) isn't installed. Add `-WhatIf` to see what it would do without changing anything.
