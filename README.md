# ALPS

> Awesome Label Printing Software

got claude to make a label printer app cuz the iposg one hard to customize

## Install

Double-click `install.cmd`, or run:

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

It installs, for the current user (no admin needed):

- ALPS to `%LOCALAPPDATA%\Programs\ALPS`, with a Start menu shortcut (it runs `cargo build --release` first if there's no built `alps.exe`)
- The fonts in `assets/fonts`: JetBrains Mono for the app, and Fellix Medium/ExtraBold for the label templates
- An empty iPOSG login file at `%USERPROFILE%\.alps\iposg.json`. Fill in `email`, `password`, `shop_id` and `shop_password` to use barcode lookup.

It also warns if Brother b-PAC3 (needed to preview and print labels) isn't installed. Add `-WhatIf` to see what it would do without changing anything.
