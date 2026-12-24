param([string]$Path, [string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class SagPdf {
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] public struct LASTINPUTINFO { public uint cbSize; public uint dwTime; }
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int idx);
  [DllImport("user32.dll")] public static extern int SetWindowLong(IntPtr h, int idx, int val);
  [DllImport("user32.dll")] public static extern bool SetLayeredWindowAttributes(IntPtr h, uint key, byte alpha, uint flags);
  [DllImport("user32.dll")] public static extern bool GetLastInputInfo(ref LASTINPUTINFO info);
  [DllImport("user32.dll")] public static extern uint GetTickCount();
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
  public static void ShowRestore(IntPtr h) { ShowWindow(h, 9); }
  public static void Click(int x, int y) {
    SetCursorPos(x, y);
    mouse_event(2, 0, 0, 0, UIntPtr.Zero);
    mouse_event(4, 0, 0, 0, UIntPtr.Zero);
  }
  public static bool IdleFor(uint ms) {
    var info = new LASTINPUTINFO(); info.cbSize = (uint)Marshal.SizeOf(typeof(LASTINPUTINFO));
    if (!GetLastInputInfo(ref info)) return true;
    return (GetTickCount() - info.dwTime) >= ms;
  }
}
"@
$enc = New-Object System.Text.UTF8Encoding($false)
function Kill-Spawned($before) {
  Get-Process wpsufd -ErrorAction SilentlyContinue | Where-Object { $before -notcontains $_.Id } | ForEach-Object { try { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue } catch {} }
}
$before = @(Get-Process wpsufd -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
$prevFg = [SagPdf]::GetForegroundWindow()
$prevClip = Get-Clipboard -Raw -ErrorAction SilentlyContinue
$prevCur = New-Object SagPdf+POINT
[SagPdf]::GetCursorPos([ref]$prevCur) | Out-Null
$text = ''
try {
  $ufd = Get-ChildItem (Join-Path $env:LOCALAPPDATA 'Kingsoft\Kingsoft PDF') -Recurse -Filter 'wpsufd.exe' -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName
  if (-not $ufd) { throw 'wpsufd.exe not found' }
  Start-Process -FilePath $ufd -ArgumentList ('"' + $Path + '"')
  $proc = $null
  for ($i = 0; $i -lt 25; $i++) {
    Start-Sleep -Milliseconds 500
    $proc = Get-Process wpsufd -ErrorAction SilentlyContinue | Where-Object { ($before -notcontains $_.Id) -and $_.MainWindowHandle -ne 0 -and $_.MainWindowTitle } | Select-Object -First 1
    if ($proc) { break }
  }
  if (-not $proc) { throw 'wpsufd window timeout' }
  Start-Sleep -Milliseconds 2500
  $ws = New-Object -ComObject WScript.Shell
  for ($try = 0; $try -lt 2; $try++) {
    for ($w = 0; $w -lt 20; $w++) { if ([SagPdf]::IdleFor(700)) { break }; Start-Sleep -Milliseconds 300 }
    [SagPdf]::ShowRestore($proc.MainWindowHandle)
    [SagPdf]::SetForegroundWindow($proc.MainWindowHandle) | Out-Null
    Start-Sleep -Milliseconds 500
    $r = New-Object SagPdf+RECT
    [SagPdf]::GetWindowRect($proc.MainWindowHandle, [ref]$r) | Out-Null
    [SagPdf]::Click([int](($r.L + $r.R) / 2), [int](($r.T + $r.B) / 2))
    Start-Sleep -Milliseconds 400
    $ws.SendKeys('^a'); Start-Sleep -Milliseconds 600
    $ws.SendKeys('^c'); Start-Sleep -Milliseconds 1200
    $text = Get-Clipboard -Raw -ErrorAction SilentlyContinue
    if ($null -eq $text) { $text = '' }
    if ($text.Length -gt 0 -and $text -ne $prevClip) { break }
    $text = ''
  }
} catch {
  $text = ''
} finally {
  Kill-Spawned $before
  if ($prevCur) { [SagPdf]::SetCursorPos($prevCur.X, $prevCur.Y) | Out-Null }
  if ($prevFg -ne [IntPtr]::Zero) { try { [SagPdf]::SetForegroundWindow($prevFg) | Out-Null } catch {} }
  if ($null -ne $prevClip -and $prevClip.Length -gt 0) { try { Set-Clipboard -Value $prevClip } catch {} }
}
[IO.File]::WriteAllText($Out, $text, $enc)
exit 0
