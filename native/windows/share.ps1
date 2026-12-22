$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName UIAutomationClient
$owner,$handle = $env:OV_TARGET.Split('/')
$process = Get-Process -Id ([int]$owner)
if ($process.ProcessName -notin @('Teams','ms-teams')) { throw 'Choose Teams' }
$window = [Windows.Automation.AutomationElement]::FromHandle([IntPtr]([long]$handle))
if ($window.Current.ProcessId -ne [int]$owner -or $window.Current.IsOffscreen) { throw 'Window unavailable' }
$controls = $window.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)
foreach ($element in $controls) {
    try {
        $type = $element.Current.ControlType.ProgrammaticName
        if ($type -notin @('ControlType.Button','ControlType.Group','ControlType.Image','ControlType.Pane') -or $element.Current.IsOffscreen) { continue }
        $name = $element.Current.Name.Trim()
    } catch { continue }
    if ($type -eq 'ControlType.Button' -and $name -in @('Stop sharing','Parar de compartilhar','Parar compartilhamento')) { 'you'; break }
    if ($type -ne 'ControlType.Button' -and $name -match '^(?:Content shared by|Conte.do compartilhado por) (.{1,120})$') { $Matches[1]; break }
}
