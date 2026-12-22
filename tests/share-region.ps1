$ErrorActionPreference = 'Stop'
$env:OV_REGION = '1'
# Run the actual UI Automation selection loop with synthetic element properties.
$source = Get-Content -Raw native/windows/share.ps1
$loop = [scriptblock]::Create($source.Substring($source.IndexOf('$region =')))
function Read-Region($controls, $scale) {
    $window = @{ Current = @{ BoundingRectangle = @{ Left = -1600; Top = -80; Width = 1200*$scale; Height = 800*$scale } } }
    & $loop
}
foreach ($scale in @(1,1.5,2)) {
    $element = @{ Current = @{
        Name = 'Content shared by Sam'
        ControlType = @{ ProgrammaticName = 'ControlType.Group' }
        IsOffscreen = $false
        BoundingRectangle = @{ Left = -1600+120*$scale; Top = -80+80*$scale; Width = 960*$scale; Height = 640*$scale }
    } }
    $result = (Read-Region @($element) $scale) | ConvertFrom-Json
    if ($result[0] -ne 'Sam' -or $result[1].Count -ne 6 -or $result[1][2] / $result[1][0] -ne 0.1 -or $result[1][3] / $result[1][1] -ne 0.1) { throw 'Bad relative bounds' }
    if (Read-Region @($element,$element) $scale) { throw 'Ambiguous presentation' }
    $element.Current.IsOffscreen = $true
    if (Read-Region @($element) $scale) { throw 'Hidden presentation' }
}
