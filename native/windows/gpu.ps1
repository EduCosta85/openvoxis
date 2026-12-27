$ErrorActionPreference='Stop'
$rows=Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -OperationTimeoutSec 3
$engines=$rows | Where-Object {
   $null -ne $_.UtilizationPercentage -and $_.UtilizationPercentage -ge 0 -and $_.Name
} | Group-Object { $_.Name -replace '^pid_\d+_', '' } | ForEach-Object {
   ($_.Group | Measure-Object -Property UtilizationPercentage -Sum).Sum
}
if ($null -ne $engines) { [Math]::Min(100,[int](($engines|Measure-Object -Maximum).Maximum)) }
