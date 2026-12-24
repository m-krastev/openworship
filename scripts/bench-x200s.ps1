# How to run (on the Windows laptop):
#   1. Close OpenLP. Copy %APPDATA%\openlp\data to C:\bench-data (the benchmark uses the copy).
#   2. Put this file in the unzipped OpenWorship folder, next to openworship.exe (or pass
#      -OpenWorshipExe C:\path\to\openworship.exe). Connect the projector. Plug in the power.
#   3. In that folder, Shift + right-click > "Open PowerShell window here", then:
#        powershell -ExecutionPolicy Bypass -File .\bench-x200s.ps1 -DataDir C:\bench-data
#      Add -VideoFile C:\path\to\video.mp4 to measure mpv too; -Apps OpenWorship for one program.
#   4. Leave the laptop alone (3-4 minutes per program per run, 3 runs). Results: the
#      bench-<date> folder next to this file; summary.txt first.
<#
.SYNOPSIS
  Measures OpenWorship (and OpenLP, if it is installed) on the church laptop: start-up time,
  memory, slide-step delay and CPU use with a video background, during slide fades and while
  mpv plays a video.

.DESCRIPTION
  For the ThinkPad X200s (Core 2 Duo, 4 GB, Intel GMA 4500MHD, 64-bit Windows 10), but it runs
  on any Windows 10 PC. Windows PowerShell 5.1, nothing to install. Run it from the unzipped
  OpenWorship folder, with the projector (or a second screen) connected:

    powershell -ExecutionPolicy Bypass -File .\bench-x200s.ps1 -DataDir C:\bench-data

  What it measures, -Runs times for each program:
    startup_ms        program started -> first HTTP 200 from its API (OpenWorship /api/info,
                      OpenLP /api/v2/core/system). Run 1 is the coldest; for a truly cold start,
                      restart Windows and use -Runs 1.
    idle_ws_mb_*      memory (working set) after it settled with the projector window open:
                      the server, mpv, the projector browser, the console browser, and in total.
    idle_cpu_pct_*    CPU while nothing happens.
    step_http_ms      "next slide" request -> its answer (OpenWorship POST /api/live/next,
                      OpenLP POST /api/v2/controller/progress).
    step_ws_ms        "next slide" request -> the new state arriving on the WebSocket, which is
                      what the projector and phones wait for.
    fades_cpu_pct_*   CPU while stepping a slide every -FadeIntervalMs (each step is a fade when
                      slide transitions are on).
    bgvideo_cpu_pct_* CPU while a theme with a video background is live (played by the
                      projector browser). OpenWorship: the theme given by -VideoTheme, else the
                      first theme with a video background. OpenLP: you put one live when asked.
    mpv_cpu_pct_*     CPU while mpv plays -VideoFile on the projector (OpenWorship only), and
                      what mpv chose: hardware decoder (hwdec-current), video output, GPU API.
  CPU is a share of the whole computer: 100 = both cores fully busy.

  Results go to a folder next to this script (or -OutDir): results.csv (every value),
  steps.csv (every slide step), summary.csv and summary.txt (median, min, max over the runs),
  system.txt (the computer, its graphics driver and Windows version).

  Use a copy of the OpenLP data (-DataDir): the benchmark puts songs live, and with song usage
  tracking on, they are recorded. OpenLP itself always uses its own data: it only reads songs
  here, but close it and keep a backup anyway. Don't use the computer while it runs.

.EXAMPLE
  .\bench-x200s.ps1 -DataDir C:\bench-data -VideoFile C:\Videos\loop-720p.mp4
.EXAMPLE
  .\bench-x200s.ps1 -Apps OpenLP -Runs 5
#>
[CmdletBinding()]
param(
  [int]$Runs = 3,
  [ValidateSet('OpenWorship', 'OpenLP', 'Both')][string]$Apps = 'Both',
  [string]$OpenWorshipExe = '',
  [string]$DataDir = '',
  [int]$Port = 4406,
  [string]$OpenLPExe = '',
  [int]$OpenLPPort = 4316,
  [string]$OpenLPUser = '',
  [string]$OpenLPPassword = '',
  [int]$Steps = 30,
  [int]$StepIntervalMs = 700,
  [int]$FadeIntervalMs = 1000,
  [int]$SampleSeconds = 20,
  [int]$SettleSeconds = 20,
  [string]$VideoTheme = '',
  [string]$VideoFile = '',
  [int]$ProjectorScreen = -1,
  [switch]$NoConsole,
  [switch]$NonInteractive,
  [string]$OutDir = ''
)

Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
$Invariant = [Globalization.CultureInfo]::InvariantCulture
Add-Type -AssemblyName System.Net.Http
Add-Type -AssemblyName System.Windows.Forms

# ---------------------------------------------------------------------------------------------
# Small helpers

function Fmt([double]$v, [int]$digits = 1) {
  return $v.ToString('F' + $digits, $Invariant)
}

function Say([string]$text) {
  Write-Host ('[' + (Get-Date).ToString('HH:mm:ss') + '] ' + $text)
}

function Get-Median([double[]]$values) {
  if ($null -eq $values -or $values.Count -eq 0) { return [double]::NaN }
  $s = @($values | Sort-Object)
  $n = $s.Count
  if ($n % 2 -eq 1) { return [double]$s[($n - 1) / 2] }
  return ([double]$s[$n / 2 - 1] + [double]$s[$n / 2]) / 2
}

function Get-Percentile([double[]]$values, [double]$p) {
  if ($null -eq $values -or $values.Count -eq 0) { return [double]::NaN }
  $s = @($values | Sort-Object)
  $i = [Math]::Ceiling($p / 100 * $s.Count) - 1
  if ($i -lt 0) { $i = 0 }
  return [double]$s[[int]$i]
}

$Results = New-Object System.Collections.Generic.List[object]
$StepRows = New-Object System.Collections.Generic.List[object]

function Add-Result([string]$app, [int]$run, [string]$metric, $value, [string]$unit, [string]$note = '') {
  $text = $value
  if ($value -is [double] -or $value -is [single] -or $value -is [int] -or $value -is [long]) {
    if ([double]::IsNaN([double]$value)) { $text = '' } else { $text = Fmt ([double]$value) 1 }
  }
  $Results.Add([pscustomobject]@{ app = $app; run = $run; metric = $metric; value = $text; unit = $unit; note = $note })
  if ($text -ne '') { Say ("  {0} run {1}: {2} = {3} {4} {5}" -f $app, $run, $metric, $text, $unit, $note) }
}

# ---------------------------------------------------------------------------------------------
# HTTP (HttpClient: much faster than Invoke-WebRequest in Windows PowerShell 5.1)

$handler = New-Object System.Net.Http.HttpClientHandler
$handler.UseProxy = $false
$Http = New-Object System.Net.Http.HttpClient($handler)
$Http.Timeout = [TimeSpan]::FromSeconds(15)
$script:AuthHeader = ''

function New-Request([string]$method, [string]$url, [string]$json) {
  $req = New-Object System.Net.Http.HttpRequestMessage((New-Object System.Net.Http.HttpMethod($method)), $url)
  if ($null -ne $json -and $json -ne '') {
    $req.Content = New-Object System.Net.Http.StringContent($json, [Text.Encoding]::UTF8, 'application/json')
  }
  if ($script:AuthHeader -ne '') { [void]$req.Headers.TryAddWithoutValidation('Authorization', $script:AuthHeader) }
  return $req
}

# Returns @{ Status; Body } (Status 0: no answer).
function Invoke-Api([string]$method, [string]$url, [string]$json = '') {
  try {
    $resp = $Http.SendAsync((New-Request $method $url $json)).GetAwaiter().GetResult()
    $body = $resp.Content.ReadAsStringAsync().GetAwaiter().GetResult()
    return @{ Status = [int]$resp.StatusCode; Body = $body }
  } catch {
    return @{ Status = 0; Body = $_.Exception.Message }
  }
}

# Polls GET url until it answers 200; returns the milliseconds since $sw started, or -1.
function Wait-Http200([string]$url, [Diagnostics.Stopwatch]$sw, [int]$timeoutSec, $proc) {
  $quick = New-Object System.Net.Http.HttpClient($handler, $false)
  $quick.Timeout = [TimeSpan]::FromSeconds(2)
  try {
    while ($sw.Elapsed.TotalSeconds -lt $timeoutSec) {
      try {
        $r = $quick.GetAsync($url).GetAwaiter().GetResult()
        if ([int]$r.StatusCode -eq 200) { return [double]$sw.Elapsed.TotalMilliseconds }
      } catch { }
      if ($proc -and $proc.HasExited) { return -1 }
      Start-Sleep -Milliseconds 25
    }
    return -1
  } finally {
    $quick.Dispose()
  }
}

# ---------------------------------------------------------------------------------------------
# WebSocket (System.Net.WebSockets, in .NET 4.5)

function Open-Ws([string]$url) {
  $ws = New-Object System.Net.WebSockets.ClientWebSocket
  [void]$ws.ConnectAsync([Uri]$url, [Threading.CancellationToken]::None).Wait(10000)
  $buf = New-Object byte[] 65536
  $rest = New-Object byte[] 65536
  $w = @{
    Socket = $ws
    Buf = $buf
    Seg = New-Object System.ArraySegment[byte] -ArgumentList (, $buf)
    Rest = New-Object System.ArraySegment[byte] -ArgumentList (, $rest)
    Task = $null
  }
  $w.Task = $ws.ReceiveAsync($w.Seg, [Threading.CancellationToken]::None)
  return $w
}

# The message whose receive just completed (its first 64 KB as text); starts the next receive.
function Complete-WsMessage($w) {
  $r = $w.Task.GetAwaiter().GetResult()
  if ($r.MessageType -eq [System.Net.WebSockets.WebSocketMessageType]::Close) { throw 'The WebSocket was closed' }
  $text = [Text.Encoding]::UTF8.GetString($w.Buf, 0, $r.Count)
  while (-not $r.EndOfMessage) {
    $r = $w.Socket.ReceiveAsync($w.Rest, [Threading.CancellationToken]::None).GetAwaiter().GetResult()
  }
  $w.Task = $w.Socket.ReceiveAsync($w.Seg, [Threading.CancellationToken]::None)
  return $text
}

function Clear-Ws($w) {
  while ($w.Task.IsCompleted) { [void](Complete-WsMessage $w) }
}

function Close-Ws($w) {
  if ($null -eq $w) { return }
  try { $w.Socket.Abort(); $w.Socket.Dispose() } catch { }
}


# One slide step: sends the request and waits for its answer and for the WebSocket message that
# carries the new state. $isNewState gets (message text, answer body or $null) and says whether
# that message is the new state. Returns @{ HttpMs; WsMs; Status } (-1: not seen within 3 s).
function Measure-Step($w, [string]$url, [string]$json, [scriptblock]$isNewState) {
  Clear-Ws $w
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $httpTask = $Http.SendAsync((New-Request 'POST' $url $json))
  $httpMs = -1.0
  $wsMs = -1.0
  $status = 0
  $body = $null
  $early = New-Object System.Collections.Generic.List[object]
  while (($httpMs -lt 0 -or $wsMs -lt 0) -and $sw.ElapsedMilliseconds -lt 3000) {
    $tasks = @()
    $kinds = @()
    if ($httpMs -lt 0) { $tasks += $httpTask; $kinds += 'http' }
    if ($wsMs -lt 0) { $tasks += $w.Task; $kinds += 'ws' }
    $i = [Threading.Tasks.Task]::WaitAny([Threading.Tasks.Task[]]$tasks, 50)
    if ($i -lt 0) { continue }
    $ms = [double]$sw.Elapsed.TotalMilliseconds
    if ($kinds[$i] -eq 'http') {
      $httpMs = $ms
      try {
        $resp = $httpTask.GetAwaiter().GetResult()
        $status = [int]$resp.StatusCode
        $body = $resp.Content.ReadAsStringAsync().GetAwaiter().GetResult()
      } catch { $status = 0 }
      # A state message that came before the answer.
      foreach ($e in $early) {
        if (& $isNewState $e.Text $body) { $wsMs = $e.Ms; break }
      }
    } else {
      $text = Complete-WsMessage $w
      if (& $isNewState $text $body) { $wsMs = $ms } elseif ($httpMs -lt 0) { $early.Add(@{ Ms = $ms; Text = $text }) }
    }
  }
  return @{ HttpMs = $httpMs; WsMs = $wsMs; Status = $status }
}

# ---------------------------------------------------------------------------------------------
# Processes, memory and CPU

function Get-ProcTable {
  return @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CommandLine |
      Select-Object ProcessId, ParentProcessId, Name, CommandLine)
}

# The processes in $roots and all their children, grandchildren, ...
function Get-Tree($table, [int[]]$roots) {
  $all = New-Object System.Collections.Generic.HashSet[int]
  $queue = New-Object System.Collections.Generic.Queue[int]
  foreach ($r in $roots) { if ($all.Add($r)) { $queue.Enqueue($r) } }
  while ($queue.Count -gt 0) {
    $p = $queue.Dequeue()
    foreach ($row in $table) {
      if ($row.ParentProcessId -eq $p -and $all.Add([int]$row.ProcessId)) { $queue.Enqueue([int]$row.ProcessId) }
    }
  }
  return @($all)
}

# Browser processes started with this profile folder, with their children.
function Get-BrowserGroup($table, [string]$profileMarker) {
  $roots = @($table | Where-Object { $_.CommandLine -and $_.CommandLine.Contains($profileMarker) } | ForEach-Object { [int]$_.ProcessId })
  if ($roots.Count -eq 0) { return @() }
  return Get-Tree $table $roots
}

function Get-Ram([int[]]$ids) {
  $ws = 0.0
  $priv = 0.0
  foreach ($id in $ids) {
    $p = Get-Process -Id $id -ErrorAction SilentlyContinue
    if ($p) { $ws += $p.WorkingSet64; $priv += $p.PrivateMemorySize64 }
  }
  return @{ WsMb = $ws / 1MB; PrivateMb = $priv / 1MB }
}

function Get-CpuTicks([int[]]$ids) {
  $t = @{}
  foreach ($id in $ids) {
    $p = Get-Process -Id $id -ErrorAction SilentlyContinue
    if ($p) { try { $t[$id] = $p.TotalProcessorTime.Ticks } catch { } }
  }
  return $t
}

# Whole-computer CPU from the raw counters (the counter names in Get-Counter are translated on a
# Bulgarian Windows; these class names are not).
function Get-SystemCpuRaw {
  $c = Get-CimInstance Win32_PerfRawData_PerfOS_Processor -Filter "Name='_Total'"
  return @{ Idle = [double]$c.PercentProcessorTime; Stamp = [double]$c.Timestamp_Sys100NS }
}

# CPU use of each group (hashtable name -> process ids) and of the whole computer over
# $seconds, running $during over and over meanwhile (or just waiting). Percent of the whole
# computer: 100 = every core busy.
function Measure-Cpu([hashtable]$groups, [int]$seconds, [scriptblock]$during) {
  $ids = @()
  foreach ($k in $groups.Keys) { $ids += $groups[$k] }
  $before = Get-CpuTicks $ids
  $sysBefore = Get-SystemCpuRaw
  $sw = [Diagnostics.Stopwatch]::StartNew()
  if ($during) {
    while ($sw.Elapsed.TotalSeconds -lt $seconds) { & $during }
  } else {
    Start-Sleep -Seconds $seconds
  }
  $after = Get-CpuTicks $ids
  $sysAfter = Get-SystemCpuRaw
  $elapsedTicks = $sw.Elapsed.Ticks * [Environment]::ProcessorCount
  $out = @{}
  foreach ($k in $groups.Keys) {
    $sum = 0.0
    foreach ($id in $groups[$k]) {
      if ($before.ContainsKey($id) -and $after.ContainsKey($id)) { $sum += $after[$id] - $before[$id] }
    }
    $out[$k] = 100.0 * $sum / $elapsedTicks
  }
  $dStamp = $sysAfter.Stamp - $sysBefore.Stamp
  if ($dStamp -gt 0) {
    $out['system'] = [Math]::Max(0.0, 100.0 * (1.0 - ($sysAfter.Idle - $sysBefore.Idle) / $dStamp))
  } else {
    $out['system'] = [double]::NaN
  }
  return $out
}

function Add-CpuResults([string]$app, [int]$run, [string]$phase, [hashtable]$cpu, [string]$note = '') {
  foreach ($k in ($cpu.Keys | Sort-Object)) {
    Add-Result $app $run ($phase + '_cpu_pct_' + $k) ([double]$cpu[$k]) '%' $note
  }
}

function Add-RamResults([string]$app, [int]$run, [string]$phase, [hashtable]$groups) {
  $total = 0.0
  $totalPrivate = 0.0
  foreach ($k in ($groups.Keys | Sort-Object)) {
    $ram = Get-Ram $groups[$k]
    $total += $ram.WsMb
    $totalPrivate += $ram.PrivateMb
    Add-Result $app $run ($phase + '_ws_mb_' + $k) ([double]$ram.WsMb) 'MB' ('' + @($groups[$k]).Count + ' processes')
  }
  Add-Result $app $run ($phase + '_ws_mb_total') ([double]$total) 'MB'
  Add-Result $app $run ($phase + '_private_mb_total') ([double]$totalPrivate) 'MB'
}

function Stop-Tree($table, [int[]]$roots) {
  foreach ($id in (Get-Tree $table $roots)) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
}

# ---------------------------------------------------------------------------------------------
# The browser for the console window (as src/display_launch.rs looks for it)

function Find-Browser {
  $bases = @(${env:ProgramFiles(x86)}, $env:ProgramFiles, $env:LOCALAPPDATA) | Where-Object { $_ }
  foreach ($b in $bases) {
    foreach ($rel in 'Microsoft\Edge\Application\msedge.exe', 'Google\Chrome\Application\chrome.exe', 'Chromium\Application\chrome.exe') {
      $p = Join-Path $b $rel
      if (Test-Path $p) { return $p }
    }
  }
  return $null
}

function Get-ProjectorBounds {
  $screens = @([System.Windows.Forms.Screen]::AllScreens)
  if ($ProjectorScreen -ge 0 -and $ProjectorScreen -lt $screens.Count) { return $screens[$ProjectorScreen].Bounds }
  $other = @($screens | Where-Object { -not $_.Primary })
  if ($other.Count -gt 0) { return $other[$other.Count - 1].Bounds }
  return $screens[0].Bounds
}

# ---------------------------------------------------------------------------------------------
# mpv: what it chose, asked over its control pipe (\\.\pipe\openworship-mpv-<server id>)

function Get-MpvProperties([int]$serverPid) {
  $props = 'hwdec-current', 'current-vo', 'current-gpu-context', 'video-codec', 'width', 'height', 'container-fps', 'frame-drop-count', 'decoder-frame-drop-count'
  $out = [ordered]@{}
  $pipe = New-Object System.IO.Pipes.NamedPipeClientStream('.', ('openworship-mpv-' + $serverPid), [System.IO.Pipes.PipeDirection]::InOut)
  try {
    $pipe.Connect(3000)
    $writer = New-Object System.IO.StreamWriter($pipe)
    $writer.AutoFlush = $true
    $reader = New-Object System.IO.StreamReader($pipe)
    $id = 9000
    foreach ($p in $props) {
      $id++
      $writer.Write('{"command":["get_property","' + $p + '"],"request_id":' + $id + "}`n")
      $value = 'n/a'
      for ($n = 0; $n -lt 50; $n++) {
        $line = $reader.ReadLine()
        if ($null -eq $line) { break }
        if ($line -match ('"request_id":\s*' + $id + '\b')) {
          if ($line -match '"data":\s*"([^"]*)"') { $value = $Matches[1] }
          elseif ($line -match '"data":\s*([-0-9.]+|true|false|null)') { $value = $Matches[1] }
          break
        }
      }
      $out[$p] = $value
    }
  } catch {
    $out['error'] = $_.Exception.Message
  } finally {
    $pipe.Dispose()
  }
  return $out
}

# ---------------------------------------------------------------------------------------------
# OpenWorship

$ConsoleProfile = Join-Path $env:TEMP 'openworship-bench-console'

function Get-OwGroups($table, $server) {
  $tree = Get-Tree $table @($server.Id)
  $mpv = @($table | Where-Object { $_.Name -eq 'mpv.exe' -and $tree -contains [int]$_.ProcessId } | ForEach-Object { [int]$_.ProcessId })
  $g = @{
    server = @($server.Id)
    # Its browser, or the light projector window when Settings has it switched on.
    projector = @(Get-BrowserGroup $table 'openworship-display-profile') + @($table | Where-Object { $_.Name -eq 'openworship-projector.exe' -and $tree -contains [int]$_.ProcessId } | ForEach-Object { [int]$_.ProcessId })
    mpv = $mpv
  }
  if (-not $NoConsole) { $g['console'] = @(Get-BrowserGroup $table 'openworship-bench-console') }
  return $g
}

function Find-Song([string]$base) {
  $list = Invoke-Api 'GET' ($base + '/api/songs?q=&limit=40')
  if ($list.Status -ne 200) { throw ('GET /api/songs answered ' + $list.Status + ': ' + $list.Body) }
  $best = $null
  $bestCount = 0
  # Assigned first: Windows PowerShell 5.1 sends a JSON array down a pipeline as one object.
  $songs = ConvertFrom-Json -InputObject $list.Body
  foreach ($s in $songs) {
    $r = Invoke-Api 'GET' ($base + '/api/songs/' + $s.id)
    if ($r.Status -ne 200) { continue }
    $item = ConvertFrom-Json -InputObject $r.Body
    # A song with its own audio would start mpv when it goes live.
    if ($item.PSObject.Properties['background_audio'] -and @($item.background_audio).Count -gt 0) { continue }
    $count = @($item.slides).Count
    if ($count -gt $bestCount) { $best = @{ Title = $item.title; Json = $r.Body; Slides = $count }; $bestCount = $count }
    if ($count -ge 8) { break }
  }
  if (-not $best -or $best.Slides -lt 2) { throw 'No song with two or more slides (and no linked audio) found' }
  return $best
}

function Find-VideoTheme([string]$base) {
  $r = Invoke-Api 'GET' ($base + '/api/themes')
  if ($r.Status -ne 200) { return $null }
  $themes = @(ConvertFrom-Json -InputObject $r.Body)
  if ($VideoTheme -ne '') {
    $t = @($themes | Where-Object { $_.name -eq $VideoTheme })
    if ($t.Count -eq 0) { Say ('No theme called "' + $VideoTheme + '"'); return $null }
    return $t[0].name
  }
  $v = @($themes | Where-Object { $_.background_type -eq 'video' })
  if ($v.Count -eq 0) { return $null }
  return $v[0].name
}

function Invoke-OpenWorshipRun([int]$run, [string]$exe) {
  $app = 'OpenWorship'
  $base = 'http://127.0.0.1:' + $Port
  if ((Invoke-Api 'GET' ($base + '/api/info')).Status -ne 0) { throw ('Something already answers on port ' + $Port + ': quit it first') }
  $owArgs = @('--no-open', '--port', "$Port")
  if ($DataDir -ne '') { $owArgs += @('--data-dir', ('"' + $DataDir + '"')) }

  Say ("OpenWorship run $run of $Runs")
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $server = Start-Process -FilePath $exe -ArgumentList $owArgs -PassThru
  $console = $null
  $ws = $null
  try {
    $startMs = Wait-Http200 ($base + '/api/info') $sw 120 $server
    if ($startMs -lt 0) { throw 'OpenWorship did not answer within 120 s (see %LOCALAPPDATA%\OpenWorship\openworship.log)' }
    Add-Result $app $run 'startup_ms' $startMs 'ms'

    $state = Invoke-Api 'GET' ($base + '/api/state')
    if ($run -eq 1 -and $DataDir -eq '' -and $state.Body -match '"song_usage_tracking":true') {
      Say 'Warning: song usage tracking is on and no -DataDir copy is used: the test songs will be recorded.'
    }

    # The projector window, opened by OpenWorship itself (as View > Show display does).
    $b = Get-ProjectorBounds
    $launch = '{"left":' + $b.X + ',"top":' + $b.Y + ',"width":' + $b.Width + ',"height":' + $b.Height + ',"auto":false}'
    $r = Invoke-Api 'POST' ($base + '/api/display/launch') $launch
    if ($r.Status -ne 200) { Say ('The projector window did not open: ' + $r.Body) }

    if (-not $NoConsole) {
      $browser = Find-Browser
      if ($browser) {
        $consoleArgs = @(('--app=' + $base + '/control'), ('--user-data-dir="' + $ConsoleProfile + '"'), '--no-first-run', '--no-default-browser-check')
        $console = Start-Process -FilePath $browser -ArgumentList $consoleArgs -PassThru
      } else {
        Say 'No Edge or Chrome found: no console window'
      }
    }

    # A song live, then let everything settle.
    $song = Find-Song $base
    $live = '{"item":' + $song.Json + ',"slide_index":0,"service_index":null}'
    $r = Invoke-Api 'POST' ($base + '/api/live') $live
    if ($r.Status -ne 200) { throw ('Putting a song live failed: ' + $r.Status + ' ' + $r.Body) }
    Say ('  Live: "' + $song.Title + '" (' + $song.Slides + ' slides); settling for ' + $SettleSeconds + ' s')
    Start-Sleep -Seconds $SettleSeconds

    $groups = Get-OwGroups (Get-ProcTable) $server
    if (@($groups['projector']).Count -eq 0) { Say '  Note: no projector window found (is Edge or Chrome installed?)' }
    Add-RamResults $app $run 'idle' $groups
    Add-CpuResults $app $run 'idle' (Measure-Cpu $groups $SampleSeconds $null)

    # Slide steps: forward to the last slide, back to the first, and so on.
    $ws = Open-Ws ('ws://127.0.0.1:' + $Port + '/ws?role=bench')
    Start-Sleep -Milliseconds 500
    $index = 0
    $dir = 1
    $http = @()
    $wsTimes = @()
    $isNew = {
      param($text, $body)
      if ($null -eq $body) { return $false }
      if (-not ($body -match '^\{"version":(\d+)')) { return $false }
      $want = [long]$Matches[1]
      if (-not ($text -match '^\{"version":(\d+)')) { return $false }
      return ([long]$Matches[1] -ge $want)
    }
    for ($s = 1; $s -le $Steps; $s++) {
      if ($index + $dir -lt 0 -or $index + $dir -ge $song.Slides) { $dir = -$dir }
      $url = $base + $(if ($dir -gt 0) { '/api/live/next' } else { '/api/live/prev' })
      $m = Measure-Step $ws $url '' $isNew
      $index += $dir
      $StepRows.Add([pscustomobject]@{ app = $app; run = $run; step = $s; http_ms = (Fmt $m.HttpMs 1); ws_ms = (Fmt $m.WsMs 1); status = $m.Status })
      if ($m.HttpMs -ge 0) { $http += $m.HttpMs }
      if ($m.WsMs -ge 0) { $wsTimes += $m.WsMs }
      Start-Sleep -Milliseconds $StepIntervalMs
    }
    Add-Result $app $run 'step_http_ms' (Get-Median $http) 'ms' ('median of ' + $http.Count)
    Add-Result $app $run 'step_http_p95_ms' (Get-Percentile $http 95) 'ms'
    Add-Result $app $run 'step_ws_ms' (Get-Median $wsTimes) 'ms' ('median of ' + $wsTimes.Count + ' (of ' + $Steps + ')')
    Add-Result $app $run 'step_ws_p95_ms' (Get-Percentile $wsTimes 95) 'ms'

    # Fades: a slide every $FadeIntervalMs.
    $script:fadeDir = $dir
    $script:fadeIndex = $index
    $fade = {
      if ($script:fadeIndex + $script:fadeDir -lt 0 -or $script:fadeIndex + $script:fadeDir -ge $song.Slides) { $script:fadeDir = -$script:fadeDir }
      $u = $base + $(if ($script:fadeDir -gt 0) { '/api/live/next' } else { '/api/live/prev' })
      [void](Invoke-Api 'POST' $u)
      $script:fadeIndex += $script:fadeDir
      Start-Sleep -Milliseconds $FadeIntervalMs
    }
    $groups = Get-OwGroups (Get-ProcTable) $server
    Add-CpuResults $app $run 'fades' (Measure-Cpu $groups $SampleSeconds $fade) ('a slide every ' + $FadeIntervalMs + ' ms')

    # A video background (a theme with one, on the live song).
    $theme = Find-VideoTheme $base
    if ($theme) {
      $r = Invoke-Api 'POST' ($base + '/api/item/theme') ('{"target":"live","theme_name":' + (ConvertTo-Json $theme) + '}')
      if ($r.Status -eq 200 -and $r.Body -match '"live_theme":\{[^{}]*?"background_type":"video"') {
        Start-Sleep -Seconds 5
        $groups = Get-OwGroups (Get-ProcTable) $server
        Add-CpuResults $app $run 'bgvideo' (Measure-Cpu $groups $SampleSeconds $null) ('theme "' + $theme + '"')
        Add-RamResults $app $run 'bgvideo' $groups
      } else {
        Add-Result $app $run 'bgvideo' '' '' ('theme "' + $theme + '" did not show (is the theme level Global? use -VideoTheme with the global theme)')
      }
      [void](Invoke-Api 'POST' ($base + '/api/item/theme') '{"target":"live","theme_name":null}')
    } elseif ($run -eq 1) {
      Say '  No theme with a video background: bgvideo skipped (or give -VideoTheme)'
    }

    # mpv playing a video on the projector.
    if ($VideoFile -ne '') {
      $r = Invoke-Api 'POST' ($base + '/api/mpv/play') ('{"path":' + (ConvertTo-Json $VideoFile) + ',"loop_file":true}')
      if ($r.Status -eq 200) {
        Start-Sleep -Seconds 5
        $groups = Get-OwGroups (Get-ProcTable) $server
        $props = Get-MpvProperties $server.Id
        $chosen = ($props.Keys | ForEach-Object { $_ + '=' + $props[$_] }) -join '; '
        Say ('  mpv: ' + $chosen)
        Add-CpuResults $app $run 'mpv' (Measure-Cpu $groups $SampleSeconds $null) (Split-Path -Leaf $VideoFile)
        Add-RamResults $app $run 'mpv' $groups
        Add-Result $app $run 'mpv_choice' $chosen ''
        [void](Invoke-Api 'POST' ($base + '/api/mpv/stop'))
      } else {
        Add-Result $app $run 'mpv' '' '' ('mpv did not play: ' + $r.Body)
      }
    }
  } finally {
    Close-Ws $ws
    $table = Get-ProcTable
    [void](Invoke-Api 'POST' ($base + '/api/quit'))
    if (-not $server.WaitForExit(15000)) { Stop-Tree $table @($server.Id) }
    if ($console) { Stop-Tree $table @($console.Id) }
    # Anything still in the bench console profile (a browser hands windows to its first process).
    $left = @(Get-BrowserGroup (Get-ProcTable) 'openworship-bench-console')
    foreach ($id in $left) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Seconds 3
  }
}

# ---------------------------------------------------------------------------------------------
# OpenLP 3 (its remote API v2 on port 4316, WebSocket on 4317)

function Find-OpenLP {
  if ($OpenLPExe -ne '') { if (Test-Path $OpenLPExe) { return $OpenLPExe } else { return $null } }
  foreach ($b in @($env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:LOCALAPPDATA) | Where-Object { $_ }) {
    foreach ($rel in 'OpenLP\OpenLP.exe', 'Programs\OpenLP\OpenLP.exe') {
      $p = Join-Path $b $rel
      if (Test-Path $p) { return $p }
    }
  }
  return $null
}

function Get-OpenLPGroups($table, $proc) {
  return @{ openlp = @(Get-Tree $table @($proc.Id)) }
}

function Invoke-OpenLPRun([int]$run, [string]$exe) {
  $app = 'OpenLP'
  $base = 'http://127.0.0.1:' + $OpenLPPort + '/api/v2'
  if (Get-Process -Name OpenLP -ErrorAction SilentlyContinue) { throw 'OpenLP is already running: close it first' }

  Say ("OpenLP run $run of $Runs")
  $script:AuthHeader = ''
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $proc = Start-Process -FilePath $exe -PassThru
  $ws = $null
  try {
    $startMs = Wait-Http200 ($base + '/core/system') $sw 180 $proc
    if ($startMs -lt 0) { throw ('OpenLP did not answer on its remote API within 180 s (port ' + $OpenLPPort + '; Settings > Remote)') }
    Add-Result $app $run 'startup_ms' $startMs 'ms'

    $system = ConvertFrom-Json -InputObject (Invoke-Api 'GET' ($base + '/core/system')).Body
    if ($system.PSObject.Properties['login_required'] -and $system.login_required) {
      if ($OpenLPUser -eq '') { throw 'OpenLP asks for a remote login: give -OpenLPUser and -OpenLPPassword' }
      $login = Invoke-Api 'POST' ($base + '/core/login') ('{"username":' + (ConvertTo-Json $OpenLPUser) + ',"password":' + (ConvertTo-Json $OpenLPPassword) + '}')
      if ($login.Status -ne 200) { throw ('OpenLP login failed: ' + $login.Body) }
      $script:AuthHeader = (ConvertFrom-Json -InputObject $login.Body).token
    }
    $wsPort = 4317
    if ($system.PSObject.Properties['websocket_port']) { $wsPort = [int]$system.websocket_port }

    # A song live: the one with the most slides among the first search results.
    $found = Invoke-Api 'GET' ($base + '/plugins/songs/search?text=' + [Uri]::EscapeDataString('a'))
    $ids = @()
    $rows = ConvertFrom-Json -InputObject $found.Body
    foreach ($row in $rows) {
      if ($row -is [array]) { $ids += $row[0] } elseif ($row.PSObject.Properties['id']) { $ids += $row.id }
    }
    if ($ids.Count -eq 0) { throw 'OpenLP found no songs (search "a")' }
    $slides = 0
    foreach ($id in ($ids | Select-Object -First 15)) {
      [void](Invoke-Api 'POST' ($base + '/plugins/songs/live') ('{"id":' + $id + '}'))
      Start-Sleep -Milliseconds 800
      $items = ConvertFrom-Json -InputObject (Invoke-Api 'GET' ($base + '/controller/live-items')).Body
      $slides = @($items.slides).Count
      if ($slides -ge 4) { break }
    }
    if ($slides -lt 2) { throw 'No OpenLP song with two or more slides found' }
    Say ('  Live: a song with ' + $slides + ' slides; settling for ' + $SettleSeconds + ' s')
    Start-Sleep -Seconds $SettleSeconds

    $groups = Get-OpenLPGroups (Get-ProcTable) $proc
    Add-RamResults $app $run 'idle' $groups
    Add-CpuResults $app $run 'idle' (Measure-Cpu $groups $SampleSeconds $null)

    $ws = Open-Ws ('ws://127.0.0.1:' + $wsPort)
    Start-Sleep -Milliseconds 500
    $script:want = 0
    $isNew = {
      param($text, $body)
      if ($text -match '"slide"\s*:\s*(\d+)') { return ([int]$Matches[1] -eq $script:want) }
      return $true
    }
    $index = 0
    $dir = 1
    $http = @()
    $wsTimes = @()
    for ($s = 1; $s -le $Steps; $s++) {
      if ($index + $dir -lt 0 -or $index + $dir -ge $slides) { $dir = -$dir }
      $script:want = $index + $dir
      $action = $(if ($dir -gt 0) { 'next' } else { 'previous' })
      $m = Measure-Step $ws ($base + '/controller/progress') ('{"action":"' + $action + '"}') $isNew
      $index += $dir
      $StepRows.Add([pscustomobject]@{ app = $app; run = $run; step = $s; http_ms = (Fmt $m.HttpMs 1); ws_ms = (Fmt $m.WsMs 1); status = $m.Status })
      if ($m.HttpMs -ge 0) { $http += $m.HttpMs }
      if ($m.WsMs -ge 0) { $wsTimes += $m.WsMs }
      Start-Sleep -Milliseconds $StepIntervalMs
    }
    Add-Result $app $run 'step_http_ms' (Get-Median $http) 'ms' ('median of ' + $http.Count)
    Add-Result $app $run 'step_http_p95_ms' (Get-Percentile $http 95) 'ms'
    Add-Result $app $run 'step_ws_ms' (Get-Median $wsTimes) 'ms' ('median of ' + $wsTimes.Count + ' (of ' + $Steps + ')')
    Add-Result $app $run 'step_ws_p95_ms' (Get-Percentile $wsTimes 95) 'ms'

    $script:fadeDir = $dir
    $script:fadeIndex = $index
    $fade = {
      if ($script:fadeIndex + $script:fadeDir -lt 0 -or $script:fadeIndex + $script:fadeDir -ge $slides) { $script:fadeDir = -$script:fadeDir }
      $a = $(if ($script:fadeDir -gt 0) { 'next' } else { 'previous' })
      [void](Invoke-Api 'POST' ($base + '/controller/progress') ('{"action":"' + $a + '"}'))
      $script:fadeIndex += $script:fadeDir
      Start-Sleep -Milliseconds $FadeIntervalMs
    }
    $groups = Get-OpenLPGroups (Get-ProcTable) $proc
    Add-CpuResults $app $run 'fades' (Measure-Cpu $groups $SampleSeconds $fade) ('a slide every ' + $FadeIntervalMs + ' ms')

    if (-not $NonInteractive) {
      Write-Host ''
      $answer = Read-Host 'OpenLP: put a song with a video-background theme live, then press Enter (S and Enter to skip)'
      if ($answer -notmatch '^[sS]') {
        Start-Sleep -Seconds 5
        $groups = Get-OpenLPGroups (Get-ProcTable) $proc
        Add-CpuResults $app $run 'bgvideo' (Measure-Cpu $groups $SampleSeconds $null)
        Add-RamResults $app $run 'bgvideo' $groups
      }
    }
  } finally {
    Close-Ws $ws
    $table = Get-ProcTable
    [void]$proc.CloseMainWindow()
    # OpenLP may ask "are you sure?": then it is stopped.
    if (-not $proc.WaitForExit(15000)) { Stop-Tree $table @($proc.Id) }
    Start-Sleep -Seconds 3
  }
}

# ---------------------------------------------------------------------------------------------
# The computer

function Write-SystemInfo([string]$path) {
  $lines = @()
  try {
    $cs = Get-CimInstance Win32_ComputerSystem
    $lines += ('Computer: ' + $cs.Manufacturer + ' ' + $cs.Model + ', ' + (Fmt ($cs.TotalPhysicalMemory / 1GB) 1) + ' GB')
    foreach ($c in @(Get-CimInstance Win32_Processor)) { $lines += ('CPU: ' + $c.Name.Trim() + ' (' + $c.NumberOfLogicalProcessors + ' logical)') }
    foreach ($v in @(Get-CimInstance Win32_VideoController)) { $lines += ('Graphics: ' + $v.Name + ', driver ' + $v.DriverVersion + ' (' + $v.DriverDate + ')') }
    $os = Get-CimInstance Win32_OperatingSystem
    $lines += ('Windows: ' + $os.Caption + ' ' + $os.Version + ' ' + $os.OSArchitecture)
    foreach ($bat in @(Get-CimInstance Win32_Battery)) { $lines += ('Battery: status ' + $bat.BatteryStatus + ' (2 = on mains power), ' + $bat.EstimatedChargeRemaining + '%') }
    $screens = @([System.Windows.Forms.Screen]::AllScreens | ForEach-Object { '' + $_.Bounds.Width + 'x' + $_.Bounds.Height + $(if ($_.Primary) { ' (main)' } else { '' }) })
    $lines += ('Screens: ' + ($screens -join ', '))
  } catch {
    $lines += ('(could not read everything: ' + $_.Exception.Message + ')')
  }
  $lines += ('Benchmark: ' + (Get-Date).ToString('yyyy-MM-dd HH:mm') + ', runs ' + $Runs + ', steps ' + $Steps + ', samples ' + $SampleSeconds + ' s, settle ' + $SettleSeconds + ' s')
  $lines | Set-Content -Encoding UTF8 $path
  $lines | ForEach-Object { Say $_ }
}

# ---------------------------------------------------------------------------------------------
# Main

if ($OutDir -eq '') { $OutDir = Join-Path $PSScriptRoot ('bench-' + (Get-Date).ToString('yyyy-MM-dd_HHmm')) }
New-Item -ItemType Directory -Force $OutDir | Out-Null
Write-SystemInfo (Join-Path $OutDir 'system.txt')

$doOw = $Apps -eq 'OpenWorship' -or $Apps -eq 'Both'
$doLp = $Apps -eq 'OpenLP' -or $Apps -eq 'Both'

if ($doOw) {
  $exe = $OpenWorshipExe
  if ($exe -eq '') {
    foreach ($c in @((Join-Path $PSScriptRoot 'openworship.exe'), (Join-Path $PSScriptRoot '..\dist\openworship-windows-x86_64\openworship.exe'))) {
      if (Test-Path $c) { $exe = (Resolve-Path $c).Path; break }
    }
  }
  if ($exe -eq '' -or -not (Test-Path $exe)) {
    Say 'openworship.exe not found next to this script: OpenWorship skipped (or give -OpenWorshipExe)'
  } else {
    if ($VideoFile -ne '' -and -not (Test-Path $VideoFile)) { throw ('-VideoFile not found: ' + $VideoFile) }
    if ($VideoFile -ne '') { $VideoFile = (Resolve-Path $VideoFile).Path }
    for ($run = 1; $run -le $Runs; $run++) {
      try { Invoke-OpenWorshipRun $run $exe } catch { Say ('OpenWorship run ' + $run + ' failed: ' + $_.Exception.Message); Add-Result 'OpenWorship' $run 'error' '' '' $_.Exception.Message }
    }
  }
}

if ($doLp) {
  $lp = Find-OpenLP
  if (-not $lp) {
    Say 'OpenLP.exe not found: OpenLP skipped (or give -OpenLPExe)'
  } else {
    for ($run = 1; $run -le $Runs; $run++) {
      try { Invoke-OpenLPRun $run $lp } catch { Say ('OpenLP run ' + $run + ' failed: ' + $_.Exception.Message); Add-Result 'OpenLP' $run 'error' '' '' $_.Exception.Message }
    }
  }
}

$Results | Export-Csv -NoTypeInformation -Encoding UTF8 (Join-Path $OutDir 'results.csv')
$StepRows | Export-Csv -NoTypeInformation -Encoding UTF8 (Join-Path $OutDir 'steps.csv')

# Summary: median, min and max of each number over the runs.
$summary = @()
foreach ($g in ($Results | Where-Object { $_.value -ne '' -and $_.value -match '^-?[0-9.]+$' } | Group-Object app, metric)) {
  $vals = @($g.Group | ForEach-Object { [double]::Parse($_.value, $Invariant) })
  $first = $g.Group[0]
  $summary += [pscustomobject]@{
    app = $first.app
    metric = $first.metric
    unit = $first.unit
    runs = $vals.Count
    median = Fmt (Get-Median $vals) 1
    min = Fmt (($vals | Measure-Object -Minimum).Minimum) 1
    max = Fmt (($vals | Measure-Object -Maximum).Maximum) 1
  }
}
$summary | Export-Csv -NoTypeInformation -Encoding UTF8 (Join-Path $OutDir 'summary.csv')
$table = $summary | Sort-Object metric, app | Format-Table -AutoSize metric, app, median, min, max, unit, runs | Out-String -Width 200
$notes = @($Results | Where-Object { $_.metric -eq 'mpv_choice' -or $_.metric -eq 'error' -or ($_.value -eq '' -and $_.note -ne '') } |
    ForEach-Object { $_.app + ' run ' + $_.run + ' ' + $_.metric + ': ' + $_.value + ' ' + $_.note })
$text = @($table.TrimEnd(), '', 'CPU: share of the whole computer (100 = every core busy). Memory: working set.') + $notes
$text | Set-Content -Encoding UTF8 (Join-Path $OutDir 'summary.txt')
Write-Host ''
$text | ForEach-Object { Write-Host $_ }
Write-Host ''
Say ('Results: ' + $OutDir)
