<#
.SYNOPSIS
	Builds ALPS for 32-bit and 64-bit Windows and puts everything needed to
	install it into dist\ALPS (and dist\ALPS.zip).

.DESCRIPTION
	Copy dist\ALPS.zip to the PC (e.g. the till), unzip it and double-click
	install.cmd. The installer picks the 32-bit or 64-bit build to match the
	PC, so the PC doesn't need Rust.
#>
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$dist = Join-Path $root 'dist\ALPS'

$builds = @(
	@{ Target = 'i686-pc-windows-msvc'; Name = 'alps-x86.exe' },
	@{ Target = 'x86_64-pc-windows-msvc'; Name = 'alps-x64.exe' }
)

Push-Location $root
try {
	foreach ($build in $builds) {
		Write-Host "==> Building $($build.Target)" -ForegroundColor Cyan
		& rustup target add $build.Target | Out-Null
		& cargo build --release --target $build.Target
		if ($LASTEXITCODE -ne 0) { throw "Build for $($build.Target) failed." }
	}
} finally {
	Pop-Location
}

Write-Host '==> Packaging' -ForegroundColor Cyan
Remove-Item -LiteralPath $dist -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Join-Path $dist 'assets') | Out-Null
foreach ($build in $builds) {
	Copy-Item -LiteralPath (Join-Path $root "target\$($build.Target)\release\alps.exe") -Destination (Join-Path $dist $build.Name)
}
Copy-Item -LiteralPath (Join-Path $root 'install.ps1'), (Join-Path $root 'install.cmd'), (Join-Path $root 'README.md') -Destination $dist
Copy-Item -LiteralPath (Join-Path $root 'assets\fonts') -Destination (Join-Path $dist 'assets\fonts') -Recurse

$zip = Join-Path $root 'dist\ALPS.zip'
Remove-Item -LiteralPath $zip -Force -ErrorAction SilentlyContinue
Compress-Archive -Path $dist -DestinationPath $zip
Write-Host "    $zip" -ForegroundColor Green
