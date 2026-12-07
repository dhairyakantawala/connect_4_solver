# Started at boot by the \Connect4\Connect4Solver task. Restarts the server if it exits.
$root = 'C:\connect4'
while ($true) {
  & "$root\app\connect4-server.exe" 4444 4 "$root\app\book" *> "$root\server.log"
  Start-Sleep -Seconds 3
}
