$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName UIAutomationClient
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class WindowApi {
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
 [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
 [StructLayout(LayoutKind.Sequential)] public struct Rect { public int left, top, right, bottom; }
}
'@
[void][WindowApi]::SetThreadDpiAwarenessContext([IntPtr](-4))
$root = [Windows.Automation.AutomationElement]::RootElement
$choices = [Collections.ArrayList]::new()
foreach ($w in $root.FindAll([Windows.Automation.TreeScope]::Children,[Windows.Automation.Condition]::TrueCondition)) {
    try { $info = $w.Current; $handle = [IntPtr]$info.NativeWindowHandle; $title = $info.Name; $owner = $info.ProcessId } catch { continue }
    if (!$title -or !$handle.ToInt64() -or [WindowApi]::IsIconic($handle)) { continue }
    $key = "$owner/$handle"
    if (!$env:OV_TARGET) {
        [void]$choices.Add(@($key,$title))
        continue
    }
    if ($key -ne $env:OV_TARGET) { continue }
    $rect = [WindowApi+Rect]::new()
    [uint32]$current = 0
    [void][WindowApi]::GetWindowThreadProcessId($handle,[ref]$current)
    if ($current -ne $owner -or ![WindowApi]::GetWindowRect($handle,[ref]$rect)) { throw 'Window unavailable' }
    $width = $rect.right - $rect.left
    $height = $rect.bottom - $rect.top
    if ($width -lt 1 -or $height -lt 1 -or [long]$width*$height -gt 16000000) { throw 'Invalid dimensions' }
    $image = [Drawing.Bitmap]::new($width,$height)
    try {
        $graphics = [Drawing.Graphics]::FromImage($image)
        try {
            $dc = $graphics.GetHdc()
            try { if (![WindowApi]::PrintWindow($handle,$dc,2)) { throw 'Capture failed' } }
            finally { $graphics.ReleaseHdc($dc) }
        } finally { $graphics.Dispose() }
        $l,$t,$r,$b = [int[]]($env:OV_MARGINS -split ',')
        $x = [int][Math]::Ceiling($width*$l/100)
        $y = [int][Math]::Ceiling($height*$t/100)
        $w = [int][Math]::Floor($width*(100-$r)/100)-$x
        $h = [int][Math]::Floor($height*(100-$b)/100)-$y
        if ($w -lt 1 -or $h -lt 1) { throw 'Empty crop' }
        $crop = $image.Clone([Drawing.Rectangle]::new($x,$y,$w,$h),$image.PixelFormat)
        try { $crop.Save($env:OV_IMAGE,[Drawing.Imaging.ImageFormat]::Png) }
        finally { $crop.Dispose() }
    } finally { $image.Dispose() }
    '[]'
    exit 0
}
if ($env:OV_TARGET) { throw 'Window closed' }
ConvertTo-Json -Compress -InputObject $choices.ToArray()
