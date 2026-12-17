<#
.SYNOPSIS
	Installs ALPS for the current user.

.DESCRIPTION
	- Copies alps.exe to %LOCALAPPDATA%\Programs\ALPS and adds a Start menu shortcut.
	  Uses alps.exe next to this script, or target\release\alps.exe (built with
	  cargo if it is missing).
	- Installs the fonts in assets\fonts for the current user (no admin needed):
	  JetBrains Mono for the app, Fellix Medium/ExtraBold for the label templates.
	- Creates an empty iPOSG login file at %USERPROFILE%\.alps\iposg.json
	  (an existing one is left alone).
	- Warns if Brother b-PAC (needed to preview and print) is not installed.

	Run with -WhatIf to see what it would do without changing anything.

.EXAMPLE
	powershell -ExecutionPolicy Bypass -File .\install.ps1
#>
[CmdletBinding(SupportsShouldProcess)]
param(
	[string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'Programs\ALPS'),
	[string]$ConfigDir = (Join-Path $HOME '.alps'),
	[switch]$NoShortcut
)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot

function Write-Step($text) { Write-Host "==> $text" -ForegroundColor Cyan }
function Write-Ok($text) { Write-Host "    $text" -ForegroundColor Green }
function Write-Note($text) { Write-Host "    $text" -ForegroundColor Yellow }

# --- App ---------------------------------------------------------------------
Write-Step 'App'
$exe = @(
	(Join-Path $root 'alps.exe'),
	(Join-Path $root 'target\release\alps.exe')
) | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1

if (-not $exe) {
	if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
		throw 'alps.exe was not found next to install.ps1, and cargo is not installed to build it.'
	}
	if ($PSCmdlet.ShouldProcess($root, 'cargo build --release')) {
		Push-Location $root
		try {
			& cargo build --release
			if ($LASTEXITCODE -ne 0) { throw 'cargo build --release failed.' }
		} finally {
			Pop-Location
		}
	}
	$exe = Join-Path $root 'target\release\alps.exe'
}

$installedExe = Join-Path $InstallDir 'alps.exe'
if ($PSCmdlet.ShouldProcess($installedExe, "Copy $exe")) {
	New-Item -ItemType Directory -Force $InstallDir | Out-Null
	Copy-Item -LiteralPath $exe -Destination $installedExe -Force
	Write-Ok "Installed $installedExe"
}

if (-not $NoShortcut) {
	$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'ALPS.lnk'
	if ($PSCmdlet.ShouldProcess($shortcut, 'Create Start menu shortcut')) {
		$link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
		$link.TargetPath = $installedExe
		$link.WorkingDirectory = $InstallDir
		$link.Description = 'Awesome Label Printing Software'
		$link.Save()
		Write-Ok "Start menu shortcut: $shortcut"
	}
}

# --- Fonts -------------------------------------------------------------------
Write-Step 'Fonts'
$fontSource = Join-Path $root 'assets\fonts'
$fontDir = Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\Fonts'
$fontKey = 'HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Fonts'
Add-Type -AssemblyName System.Drawing

$fonts = Get-ChildItem -LiteralPath $fontSource -Filter *.ttf -ErrorAction SilentlyContinue
if (-not $fonts) { throw "No fonts found in $fontSource." }

$installedAny = $false
foreach ($font in $fonts) {
	$collection = New-Object System.Drawing.Text.PrivateFontCollection
	$collection.AddFontFile($font.FullName)
	$family = $collection.Families[0].Name
	$collection.Dispose()

	$target = Join-Path $fontDir $font.Name
	$valueName = "$family (TrueType)"
	# Registry names vary ("JetBrains Mono Regular (TrueType)"), so match on the file.
	$userFiles = @((Get-ItemProperty -Path $fontKey -ErrorAction SilentlyContinue).PSObject.Properties |
		Where-Object { $_.Value -is [string] } | ForEach-Object { $_.Value })
	$registered = $userFiles | Where-Object {
		[IO.Path]::GetFileName($_) -ieq $font.Name -and (Test-Path -LiteralPath $_)
	}
	$systemWide = Test-Path -LiteralPath (Join-Path $env:WINDIR "Fonts\$($font.Name)")

	if ($systemWide -or $registered) {
		Write-Ok "$family is already installed"
		continue
	}
	if ($PSCmdlet.ShouldProcess($family, "Install font to $target")) {
		New-Item -ItemType Directory -Force $fontDir | Out-Null
		Copy-Item -LiteralPath $font.FullName -Destination $target -Force
		New-Item -Path $fontKey -Force | Out-Null
		New-ItemProperty -Path $fontKey -Name $valueName -Value $target -PropertyType String -Force | Out-Null
		$installedAny = $true
		Write-Ok "Installed $family"
	}
}

if ($installedAny) {
	# Tell running programs (including P-touch Editor and b-PAC) about the new fonts.
	Add-Type -Namespace Alps -Name Native -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true)]
public static extern IntPtr SendMessageTimeout(IntPtr hWnd, uint Msg, UIntPtr wParam, IntPtr lParam, uint fuFlags, uint uTimeout, out UIntPtr lpdwResult);
'@
	$result = [UIntPtr]::Zero
	[Alps.Native]::SendMessageTimeout([IntPtr]0xffff, 0x001D, [UIntPtr]::Zero, [IntPtr]::Zero, 0x2, 1000, [ref]$result) | Out-Null
}

# --- iPOSG login file --------------------------------------------------------
Write-Step 'iPOSG login'
$configFile = Join-Path $ConfigDir 'iposg.json'
if (Test-Path -LiteralPath $configFile) {
	Write-Ok "$configFile already exists (left unchanged)"
} elseif ($PSCmdlet.ShouldProcess($configFile, 'Create empty iPOSG login file')) {
	New-Item -ItemType Directory -Force $ConfigDir | Out-Null
	$blank = @'
{
  "email": "",
  "password": "",
  "shop_id": 0,
  "shop_password": ""
}
'@
	# UTF-8 without a byte-order mark.
	[IO.File]::WriteAllText($configFile, $blank, (New-Object Text.UTF8Encoding $false))
	Write-Ok "Created $configFile"
	Write-Note 'Fill in your iPOSG email, password, shop_id and shop_password to use barcode lookup.'
}

# --- Brother b-PAC -----------------------------------------------------------
Write-Step 'Brother b-PAC'
if (Test-Path -LiteralPath 'Registry::HKEY_CLASSES_ROOT\bpac.Document') {
	Write-Ok 'b-PAC is installed'
} else {
	Write-Note 'b-PAC is not installed, so the label preview and printing will not work.'
	Write-Note 'Install the Brother b-PAC3 Client Component (64-bit) from Brother''s support site.'
}

Write-Step 'Done'
