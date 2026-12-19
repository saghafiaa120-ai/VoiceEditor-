param([string]$Compiler="$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe")
$ErrorActionPreference='Stop'
Push-Location $PSScriptRoot
try {
    cargo build --locked --release
    if($LASTEXITCODE){throw 'Release build failed'}
    $ff=Get-Item (Get-Command ffmpeg.exe).Source
    if($ff.Target){$ff=Get-Item $ff.Target}
    $license=Join-Path $ff.Directory.Parent.FullName 'LICENSE'
    if(!(Test-Path $license)){throw "Expected FFmpeg license at $license"}
    if(!(ffmpeg -hide_banner -filters 2>&1 | Select-String 'rubberband')){throw 'FFmpeg needs rubberband'}
    New-Item -ItemType Directory dist -Force | Out-Null
    Copy-Item target/release/voice-editor.exe dist/
    Copy-Item $ff.FullName dist/ffmpeg.exe
    Copy-Item $license dist/FFmpeg-LICENSE.txt
    & $Compiler /Qp setup.iss
    if($LASTEXITCODE){throw 'Installer build failed'}
}finally{Pop-Location}
