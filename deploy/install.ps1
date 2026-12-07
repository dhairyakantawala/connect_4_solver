# Install or upgrade the solver on hub. Runs as SYSTEM through Hub's jobs API. Touches only C:\connect4,
# its own task and its own firewall rule.
param([Parameter(Mandatory)][string]$Base)
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
$root = 'C:\connect4'
New-Item -ItemType Directory -Force $root | Out-Null
Invoke-WebRequest -UseBasicParsing "$Base/app.tgz" -OutFile "$root\app.tgz"
Remove-Item "$root\new" -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory "$root\new" | Out-Null
tar -xzf "$root\app.tgz" -C "$root\new"
if ($LASTEXITCODE) { throw 'unpack failed' }
Remove-Item "$root\app.tgz"

Stop-ScheduledTask -TaskPath '\Connect4\' -TaskName 'Connect4Solver' -ErrorAction SilentlyContinue
Get-CimInstance Win32_Process | Where-Object {
  ($_.Name -eq 'powershell.exe' -and $_.CommandLine -like "*$root\app\run.ps1*") -or $_.ExecutablePath -eq "$root\app\connect4-server.exe"
} | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep 1
Remove-Item "$root\app" -Recurse -Force -ErrorAction SilentlyContinue
Move-Item "$root\new" "$root\app"

Get-NetFirewallRule -DisplayName 'Connect4 Solver (Tailscale)' -ErrorAction SilentlyContinue | Remove-NetFirewallRule
New-NetFirewallRule -DisplayName 'Connect4 Solver (Tailscale)' -Direction Inbound -Action Allow -Protocol TCP -LocalPort 4444 `
  -RemoteAddress '100.64.0.0/10', 'fd7a:115c:a1e0::/48' -Profile Any | Out-Null

# Priority 8 = below normal, so searches never compete with the other apps on this PC.
$set = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable -Priority 8 `
  -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew
$user = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount
$act = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument "-NoProfile -NonInteractive -ExecutionPolicy Bypass -WindowStyle Hidden -File $root\app\run.ps1"
Register-ScheduledTask -TaskPath '\Connect4\' -TaskName 'Connect4Solver' -Action $act -Trigger (New-ScheduledTaskTrigger -AtStartup) -Principal $user -Settings $set `
  -Description 'Connect 4 solver on :4444 (tailnet only)' -Force | Out-Null
Start-ScheduledTask -TaskPath '\Connect4\' -TaskName 'Connect4Solver'
for ($i = 0; $i -lt 20; $i++) {
  Start-Sleep 1
  try { $r = Invoke-RestMethod 'http://127.0.0.1:4444/api/solve?w=7&h=6&b=,,,,,,' -TimeoutSec 10; "==> up, q = $($r.q -join ' '), priority $((Get-Process connect4-server).PriorityClass)"; exit 0 } catch {}
}
Get-Content "$root\server.log" -Tail 20; exit 1
