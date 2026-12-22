$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName UIAutomationClient
$owner,$handle = $env:OV_TARGET.Split('/')
$process = Get-Process -Id ([int]$owner)
if ($process.ProcessName -notin @('Teams','ms-teams')) { throw 'Choose Teams' }
$window = [Windows.Automation.AutomationElement]::FromHandle([IntPtr]([long]$handle))
if ($window.Current.ProcessId -ne [int]$owner -or $window.Current.IsOffscreen) { throw 'Window unavailable' }
$controls = $window.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)
$region = $env:OV_REGION -eq '1'
$matchBox = $null
$frame = $window.Current.BoundingRectangle
foreach ($element in $controls) {
    try {
        $type = $element.Current.ControlType.ProgrammaticName
        if ($type -notin @('ControlType.Button','ControlType.Group','ControlType.Image','ControlType.Pane') -or $element.Current.IsOffscreen) { continue }
        $name = $element.Current.Name.Trim()
    } catch { continue }
    if (!$region -and $type -eq 'ControlType.Button' -and $name -in @('Stop sharing','Parar de compartilhar','Parar compartilhamento')) { 'you'; break }
    if ($type -ne 'ControlType.Button' -and $name -match '^(?:Content shared by|Conte.do compartilhado por) (.{1,120})$') {
        if (!$region) { $Matches[1]; break }
        if ($matchBox) { return }
        $box = $element.Current.BoundingRectangle
        $matchBox = @($Matches[1],@($frame.Width,$frame.Height,($box.Left-$frame.Left),($box.Top-$frame.Top),$box.Width,$box.Height))
    }
}
if ($matchBox) { ConvertTo-Json -Compress -InputObject $matchBox }
