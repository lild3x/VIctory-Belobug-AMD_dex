@echo off
rem Run this once before playing: it makes the driver's pipelines ahead of time, so
rem that the first runs are not black at about 2 fps while the driver builds them.
rem It finds the game as start.cmd does, lets the title load once by itself (about
rem five minutes, leave its window alone), then makes every pipeline (half an hour
rem or more; Ctrl+C stops it and the next warm.cmd goes on). Again after a new
rem graphics driver or a new build of the layer; warm.cmd /book after an update of
rem the title. Then: start.cmd.
call "%~dp0start.cmd" /warm %*
set "RC=%errorlevel%"
rem Started by a double click: keep the window open to read how it went.
echo %CMDCMDLINE% | findstr /i /c:"%~nx0" >nul && pause
exit /b %RC%
