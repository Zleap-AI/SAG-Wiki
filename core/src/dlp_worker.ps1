$ErrorActionPreference = 'Stop'
[Console]::InputEncoding  = New-Object System.Text.UTF8Encoding($false)
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)
$script:Writer = $null
$script:Excel = $null
$script:Slides = $null
$script:Baseline = @{}
Get-Process -Name wps, et, wpp -ErrorAction SilentlyContinue | ForEach-Object { $script:Baseline[$_.Id] = $true }

function Get-Writer {
  if (-not $script:Writer) {
    $app = New-Object -ComObject KWPS.Application
    $app.Visible = $false
    $app.DisplayAlerts = 0
    $app.ScreenUpdating = $false
    $script:Writer = $app
  }
  $script:Writer
}
function Get-Excel {
  if (-not $script:Excel) {
    $app = New-Object -ComObject KET.Application
    $app.Visible = $false
    $app.DisplayAlerts = $false
    $app.ScreenUpdating = $false
    $app.EnableEvents = $false
    $script:Excel = $app
  }
  $script:Excel
}
function Get-Slides {
  if (-not $script:Slides) {
    $app = New-Object -ComObject KWPP.Application
    $app.Visible = $false
    $script:Slides = $app
  }
  $script:Slides
}
function Close-Apps {
  foreach ($app in @($script:Writer, $script:Excel, $script:Slides)) {
    if ($null -ne $app) { try { $app.Quit() } catch {} }
  }
  $script:Writer = $null; $script:Excel = $null; $script:Slides = $null
  # 只清理本 worker 拉起的 WPS 进程，不碰用户自己开的窗口
  Get-Process -Name wps, et, wpp -ErrorAction SilentlyContinue |
    Where-Object { -not $script:Baseline.ContainsKey($_.Id) } |
    ForEach-Object { try { Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue } catch {} }
}
function Clean([string]$s) {
  if ($null -eq $s) { return '' }
  $s = $s -replace [string][char]7, "`t"
  $s = $s -replace "`r`n", "`n"
  $s = $s -replace "`r", "`n"
  $s
}
function Get-WordText([string]$path) {
  $app = Get-Writer
  $doc = $app.Documents.Open($path, $false, $true)
  try { Clean($doc.Content.Text) } finally { try { $doc.Close(0) } catch {} }
}
function Get-ExcelText([string]$path) {
  $app = Get-Excel
  $book = $app.Workbooks.Open($path, 0, $true)
  try {
    $parts = New-Object System.Collections.Generic.List[string]
    foreach ($sheet in $book.Worksheets) {
      $v = $sheet.UsedRange.Value2
      if ($null -eq $v) { continue }
      if ($v -is [System.Array]) {
        $rows = New-Object System.Collections.Generic.List[string]
        $d1 = $v.GetLength(0); $d2 = $v.GetLength(1)
        for ($i = 1; $i -le $d1; $i++) {
          $cells = New-Object System.Collections.Generic.List[string]
          for ($j = 1; $j -le $d2; $j++) { $c = $v[$i, $j]; if ($null -ne $c) { $cells.Add([string]$c) } }
          $rows.Add(($cells -join "`t"))
        }
        $parts.Add(($rows -join "`n"))
      } else { $parts.Add([string]$v) }
    }
    ($parts -join "`n`n")
  } finally { try { $book.Close($false) } catch {} }
}
function Get-SlideText([string]$path) {
  $app = Get-Slides
  $pres = $app.Presentations.Open($path, $true, $false, $false)
  try {
    $parts = New-Object System.Collections.Generic.List[string]
    foreach ($slide in $pres.Slides) {
      foreach ($shape in $slide.Shapes) {
        try {
          if ($shape.HasTextFrame -eq -1 -and $shape.TextFrame.HasText -eq -1) {
            $parts.Add((Clean($shape.TextFrame.TextRange.Text)))
          }
        } catch {}
      }
    }
    ($parts -join "`n")
  } finally { try { $pres.Close() } catch {} }
}
function Extract([string]$path) {
  $ext = [IO.Path]::GetExtension($path).ToLowerInvariant()
  switch ($ext) {
    { $_ -in '.xls', '.xlsx', '.csv', '.et' } { return Get-ExcelText $path }
    { $_ -in '.ppt', '.pptx', '.dps' } { return Get-SlideText $path }
    { $_ -in '.doc', '.docx', '.rtf', '.wps', '.txt', '.md', '.markdown' } { return Get-WordText $path }
    '.pdf' { return Get-WordText $path }
    default { throw "unsupported extension: $ext" }
  }
}
try {
  while ($true) {
    $line = [Console]::In.ReadLine()
    if ($null -eq $line) { break }
    $line = $line.Trim()
    if ($line.Length -eq 0) { continue }
    $out = $null
    try {
      $req = $line | ConvertFrom-Json
      if ($req.cmd -eq 'quit') { [Console]::Out.WriteLine('{"ok":true}'); [Console]::Out.Flush(); break }
      $text = Extract ([string]$req.path)
      $out = @{ ok = $true; text = [string]$text } | ConvertTo-Json -Compress -Depth 4
    } catch {
      $msg = [string]$_.Exception.Message
      $out = @{ ok = $false; error = $msg } | ConvertTo-Json -Compress
    }
    [Console]::Out.WriteLine($out)
    [Console]::Out.Flush()
  }
} finally {
  Close-Apps
}
