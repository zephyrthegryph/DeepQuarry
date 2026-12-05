Set-Variable -Name "basedir" -Value "$PSScriptRoot/../.."

(Get-Content "$basedir/fluffstation.dme").Replace('#include "maps\southern_cross\southern_cross.dm"', '#include "maps\virgo_minitest\virgo_minitest.dm"') | Set-Content "$basedir/fluffstation.dme"
& "$basedir/tools/build/build.bat"
(Get-Content "$basedir/fluffstation.dme").Replace('#include "maps\virgo_minitest\virgo_minitest.dm"', '#include "maps\southern_cross\southern_cross.dm"') | Set-Content "$basedir/fluffstation.dme"
Read-Host -Prompt "Press any key to continue"
