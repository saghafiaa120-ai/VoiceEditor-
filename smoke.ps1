param([string]$Exe="$PSScriptRoot\target\release\voice-editor.exe")
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class Probe {
[DllImport("user32.dll")] public static extern IntPtr FindWindow(string cls,string title);
[DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr h,out int pid);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int height,int flags);
[DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint msg,int w,int l);
[DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h,IntPtr dc,int flags);
[DllImport("user32.dll")] public static extern int GetGuiResources(IntPtr h,int kind);
}
'@
$env:VOICE_EDITOR_HOME="$PSScriptRoot\target\probe-$PID"
$audio="$PSScriptRoot\target\voice_sample.wav"
ffmpeg -loglevel error -y -f lavfi -i "aevalsrc=0.46*sin(2*PI*440*t)*abs(sin(t*3)*cos(t*0.55))+0.12*sin(2*PI*230*t):d=40" $audio
$p=Start-Process $Exe -ArgumentList ('"'+$audio+'"') -PassThru -WindowStyle Hidden
function Invoke-ProbeMessage($m,$w,$l){[void][Probe]::SendMessage($h,$m,$w,$l)}
function Invoke-ProbeClick($x,$y){Invoke-ProbeMessage 513 1 ($x+65536*$y);Invoke-ProbeMessage 514 0 ($x+65536*$y)}
function Measure-Probe($stage){
$p.Refresh()
"$stage WS $([math]::Round($p.WorkingSet64/1MB,1)) MiB peak $([math]::Round($p.PeakWorkingSet64/1MB,1)) MiB GDI $([Probe]::GetGuiResources($p.Handle,0)) CPU $($p.CPU)"
}
function Save-Probe($name){
$b=[Drawing.Bitmap]::new(1360,800);$g=[Drawing.Graphics]::FromImage($b);$dc=$g.GetHdc();[void][Probe]::PrintWindow($h,$dc,3);$g.ReleaseHdc($dc);$g.Dispose();$b.Save("$PSScriptRoot\target\$name.png");$b.Dispose()
}
try{
for($i=0;$i -lt 100;$i++){Start-Sleep -Milliseconds 100;$h=[Probe]::FindWindow('Voice Editor','Voice Editor');$owner=0;[void][Probe]::GetWindowThreadProcessId($h,[ref]$owner);if($owner -eq $p.Id){break}}
if($owner -ne $p.Id){throw 'Test window unavailable'}
[void][Probe]::SetWindowPos($h,0,-3000,0,1376,839,84)
for($i=0;$i -lt 100;$i++){if(Test-Path "$env:VOICE_EDITOR_HOME\autosave.ve"){break};Start-Sleep -Milliseconds 150}
if(!(Test-Path "$env:VOICE_EDITOR_HOME\autosave.ve")){throw 'Import failed'}
Start-Sleep -Seconds 1
Invoke-ProbeMessage 513 1 (610+65536*360)
Invoke-ProbeMessage 512 1 (840+65536*360)
Invoke-ProbeMessage 514 0 (840+65536*360)
Measure-Probe loaded
Save-Probe workspace
Start-Sleep -Seconds 2
Measure-Probe idle
Invoke-ProbeMessage 256 83 0
Start-Sleep -Seconds 1
Save-Probe spectrum
Invoke-ProbeMessage 256 83 0
Invoke-ProbeClick 110 385
Save-Probe effect
Invoke-ProbeClick 536 371
Start-Sleep -Seconds 3
if((Get-Content "$env:VOICE_EDITOR_HOME\autosave.ve" -Raw | ConvertFrom-Json).clips.Count -ne 3){throw 'Selection edit failed'}
Measure-Probe edited
for($i=0;$i -lt 35;$i++){Invoke-ProbeMessage 256 187 0;Invoke-ProbeMessage 256 189 0;Start-Sleep -Milliseconds 60}
Start-Sleep -Seconds 1
Measure-Probe zoom
Invoke-ProbeClick 1255 22
Invoke-ProbeClick 1325 22
Save-Probe persian
}finally{
if($owner -eq $p.Id){Invoke-ProbeMessage 16 0 0;[void]$p.WaitForExit(6000)}
Remove-Item Env:VOICE_EDITOR_HOME
}
