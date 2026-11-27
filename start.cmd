@echo off
rem Plays the title natively on Windows (no Wine): finds your copy of the game, builds the
rem layer if it is not built yet, translates the title's shaders once per build, and starts
rem it with the settings of windows\recipe.env.txt over those of linux\recipe.env.txt and
rem linux\skip-pipelines.txt. start.cmd /? lists the options; README.md, "Windows", says more.
rem Run warm.cmd once before playing: without it the first runs are black or incomplete at
rem about 2 fps for minutes, while the driver builds the title's pipelines one by one.
rem The game is looked for in VICTORY_GAME_DIR, where it was found last time, the usual
rem folders of every drive, three folders deep on every drive and in your user folder, and
rem at last whole drives. A VICTORY_... variable set before the start wins over the settings
rem files; VICTORY_CARD_BUFFERS_MB comes from this PC's graphics card (scripts\pc.ps1).
rem What is found of the card and of the warm is kept (found.txt in %LOCALAPPDATA%\VIctory)
rem until the layer, the graphics driver, a /tune result or the warm change.
rem VICTORY_LINUX_ENTERS=0: Enter is not pressed for the first screens. Run it from a normal
rem window, not as administrator (the driver then keeps its shader cache elsewhere).
rem Every play keeps its own folder in %LOCALAPPDATA%\VIctory\logs (scripts\session.ps1): the
rem layer's whole log, what the PC is, how the run ended, what the layer wrote when it fell; when
rem something went wrong, a zip of it to send back. README.md, "Windows", says more.
setlocal EnableExtensions DisableDelayedExpansion
set "ROOT=%~dp0"
set "TITLE_EXE=game_scarlett_master.exe"
set "CONSOLE=series-s"
set "STATE=%LOCALAPPDATA%\VIctory"
set "REMEMBER=%STATE%\game-dir.txt"
set "GAME_DIR="
set "HOW="
set "ONLY_FIND="
set "REDO_SHADERS="
set "REBUILD="
set "WARM="
set "BOOK="
set "TUNE="
set "DEBUG=" & set "DIAG="
set "RC=0"
set "MODE=play"
set "SESSION=" & set "SESSION_NAME=" & set "LOG_OURS=" & set "MEM_OURS=" & set "CALLS_OURS="
set "SHADERS_RC=not needed"
rem What was set before this start (VICTORY_..., VKD3D_..., RUST_...), as it was: a run's env.txt
rem tells it from what the settings files and this file set (scripts\report.ps1).
if not exist "%STATE%\" mkdir "%STATE%"
2>nul > "%STATE%\env-before.txt" set VICTORY_
2>nul >> "%STATE%\env-before.txt" set VKD3D_
2>nul >> "%STATE%\env-before.txt" set RUST_

:args
if "%~1"=="" goto args_done
if "%~1"=="/?" goto usage
if /i "%~1"=="/find" set "ONLY_FIND=1" & shift & goto args
if /i "%~1"=="/shaders" set "REDO_SHADERS=1" & shift & goto args
if /i "%~1"=="/build" set "REBUILD=1" & shift & goto args
if /i "%~1"=="/warm" set "WARM=1" & shift & goto args
if /i "%~1"=="/book" set "WARM=1" & set "BOOK=-Book" & shift & goto args
if /i "%~1"=="/tune" set "TUNE=1" & shift & goto args
if /i "%~1"=="/debug" set "DEBUG=1" & shift & goto args
if /i "%~1"=="/diag" set "DEBUG=1" & set "DIAG=-Diag" & shift & goto args
if exist "%~f1\%TITLE_EXE%" set "GAME_DIR=%~f1" & set "HOW=given" & shift & goto args
if /i "%~nx1"=="%TITLE_EXE%" if exist "%~f1" set "GAME_DIR=%~dp1" & set "HOW=given" & shift & goto args
echo error: "%~1" is not an option, a folder with %TITLE_EXE%, or that file. 1>&2
set "RC=2"
goto end

:usage
echo start.cmd [folder or exe of the game] [/find] [/shaders] [/build] [/warm] [/book] [/tune] [/debug] [/diag]
echo   no arguments: find %TITLE_EXE% on this PC and play
echo   /find     only say where the game is
echo   /shaders  translate the shaders again, then play
echo   /build    build the layer again, then play
echo   /warm     make the driver's pipelines ahead of playing (what warm.cmd does)
echo   /book     as /warm, writing the title's pipelines down again first
echo   /tune     measure which most MB of title buffers on the card is fastest here, and keep it
echo   /debug    play, with the run's logs packed to send back ^(every play keeps them in %%LOCALAPPDATA%%\VIctory\logs^)
echo   /diag     as /debug, with the diagnostics build target\diag ^(device-removed breadcrumbs; built if it is not^)
goto end

:args_done
if defined DEBUG set "MODE=debug"
if defined DIAG set "MODE=diag"
if not defined GAME_DIR call :find_game
if not defined GAME_DIR (
  echo error: %TITLE_EXE% was not found on this PC. 1>&2
  echo Give its folder: start.cmd "D:\path\to\the\game"  ^(or set VICTORY_GAME_DIR^). 1>&2
  set "RC=2"
  goto end
)
if "%GAME_DIR:~-1%"=="\" set "GAME_DIR=%GAME_DIR:~0,-1%"
echo == game: "%GAME_DIR%\%TITLE_EXE%" [%HOW%]
if not exist "%STATE%\" mkdir "%STATE%"
> "%REMEMBER%" (set /p "=%GAME_DIR%" < nul)
if defined ONLY_FIND goto end

rem ---- the layer: the release, else this checkout's build; /diag: target\diag ----
set "RUNNER="
set "PROFILE=release"
if defined DIAG set "PROFILE=diag"
if not defined REBUILD call :find_runner
if not defined RUNNER call :build
if not defined RUNNER set "RC=2" & goto end
echo == layer: "%RUNNER%"
rem /debug: an executable beside this file (the extracted release) is found before the one
rem this checkout builds; said, as it may not be this branch's code.
if defined DEBUG if /i not "%RUNNER%"=="%ROOT%target\%PROFILE%\victory.exe" echo warning: the layer is "%RUNNER%", not this checkout's build ^(target\%PROFILE%\victory.exe^): it may not have this branch's code. Move it away, or start.cmd /build, to run the branch.
for %%R in ("%RUNNER%") do set "BUILD_ID=%%~tzR"
net session >nul 2>&1 && echo warning: this window runs as administrator; a normal window is better ^(the driver's shader cache^).

rem ---- the layer's settings and where it keeps what it makes ----
if not defined VICTORY_CACHE_DIR set "VICTORY_CACHE_DIR=%STATE%\cache-pareto"
call :settings
if errorlevel 1 set "RC=2" & goto end

rem ---- the title's shaders, ahead of the run: once per build (target\diag: the release's) ----
if "%PROFILE%"=="diag" goto ready
set "STAMP=%VICTORY_CACHE_DIR%\shaders-done.txt"
set "DONE_ID="
if exist "%STAMP%" set /p "DONE_ID=" < "%STAMP%"
if defined REDO_SHADERS set "DONE_ID="
if "%DONE_ID%"=="%BUILD_ID%" goto ready
if not exist "%GAME_DIR%\shaders.rpf" (
  echo warning: no shaders.rpf beside the game: is this the complete copy? Shaders are translated as the run needs them.
  goto ready
)
echo == translating the title's shaders, once per build of the layer ^(minutes; Ctrl+C stops it and the next start goes on^)
"%RUNNER%" shaders "%GAME_DIR%\shaders.rpf"
rem (A set in a .cmd file sets errorlevel to 0: the code is compared as it was kept.)
set "SHADERS_RC=%errorlevel%"
if not "%SHADERS_RC%"=="0" (
  echo warning: the shader translation stopped early; the run translates what it needs itself.
  goto ready
)
if not exist "%VICTORY_CACHE_DIR%\" mkdir "%VICTORY_CACHE_DIR%"
> "%STAMP%" (set /p "=%BUILD_ID%" < nul)

:ready
if defined WARM goto warm
if defined TUNE goto tune
rem Pipelines not made for this build and driver: asks (Y/N) whether to make them first.
if not "%WARMED%"=="yes" call :ask_warm
rem The first screens wait for "A": Enter is pressed at 40, 50, 60, 75 and 90 s (as linux/play.sh).
if not defined VICTORY_KEYS if not "%VICTORY_LINUX_ENTERS%"=="0" set "VICTORY_KEYS=40:Enter,50:Enter,60:Enter,75:Enter,90:Enter"
echo == starting the title: with warm caches the world comes about a minute after this ^(the first screens wait for Enter^); F8 frees the mouse
if defined SESSION goto play_session
echo warning: no folder for this run's logs ^(PowerShell did not make one^): nothing of this run is kept.
:play_plain
pushd "%ROOT%"
"%RUNNER%" run "%GAME_DIR%\%TITLE_EXE%" --console %CONSOLE% --execute
set "RC=%errorlevel%"
popd
echo == the title ended: exit %RC%
goto end

rem Every play runs from scripts\session.ps1: the layer's whole log (info, and its memory lines),
rem what the PC is and how the run ended go to its folder, with no name nor folder of the user in
rem them, and a zip of it when something went wrong (/debug, /diag: always). The window shows
rem what it did. If the title did not start from there (no run.txt), it starts as before.
rem SHADERS_RC goes by the environment: as an argument, a negative code would look like a name.
:play_session
rem What the layer writes when it falls (crash-<pid>.txt, its dump, hang-<pid>-<n>.txt) goes to
rem this run's folder, whatever was set before: it is what a tester sends back. Set here, not
rem earlier: the title's run of a warm asked for before playing is not this run.
set "VICTORY_CRASH_DIR=%SESSION%"
if defined LOG_OURS set "VICTORY_LOG=info"
if not defined VICTORY_MEM_DEBUG set "VICTORY_MEM_DEBUG=1" & set "MEM_OURS=1"
rem /debug, /diag: the title's calls into our modules are kept too (VICTORY_CALLS_TITLE=1). Not in
rem a plain play: it puts a stub on every import, and that was not played with yet.
if defined DEBUG if not defined VICTORY_CALLS_TITLE set "VICTORY_CALLS_TITLE=1" & set "CALLS_OURS=1"
powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\session.ps1" -Runner "%RUNNER%" -Game "%GAME_DIR%\%TITLE_EXE%" -Root "%ROOT:~0,-1%" -State "%STATE%" -Session "%SESSION%" -Console %CONSOLE% -Mode %MODE% -Found "%HOW%"
set "RC=%errorlevel%"
rem (run*.txt: a run.txt that could not be cleaned is run-NOT-CLEANED.txt, and the title started.)
if exist "%SESSION%\run*.txt" goto end
echo warning: the title did not start from scripts\session.ps1 ^(exit %RC%^): it starts as before, and nothing of this run is kept.
if defined LOG_OURS set "VICTORY_LOG=warn"
if defined MEM_OURS set "VICTORY_MEM_DEBUG="
if defined CALLS_OURS set "VICTORY_CALLS_TITLE="
goto play_plain

:warm
powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\warm.ps1" -Runner "%RUNNER%" -Exe "%GAME_DIR%\%TITLE_EXE%" -Console %CONSOLE% -State "%STATE%" %BOOK%
set "RC=%errorlevel%"
goto end

rem Y: what warm.cmd does, then the title. N (or no keyboard to ask): the title as it is.
:ask_warm
echo == The driver's pipelines are not made yet for this build of the layer and this graphics driver.
echo    Without them the first runs are black or incomplete at about 2 fps for minutes.
echo    Making them takes about five minutes of the title loading by itself, then a
echo    quarter of an hour or more in the background, once. ^(warm.cmd does the same.^)
choice /c YN /m "   Make them now, then play" 2>nul
if not errorlevel 1 exit /b 0
if errorlevel 2 exit /b 0
powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\warm.ps1" -Runner "%RUNNER%" -Exe "%GAME_DIR%\%TITLE_EXE%" -Console %CONSOLE% -State "%STATE%"
if errorlevel 1 echo == the pipelines are not all made: playing as it is ^(warm.cmd goes on where it stopped^).
exit /b 0

rem Measures the most MB of title buffers on the card (scripts\tune.ps1). Only with the
rem pipelines made: frames that wait for the driver say nothing.
:tune
if not "%WARMED%"=="yes" (
  echo error: run warm.cmd first: while the driver still builds its pipelines the frames measured say nothing. 1>&2
  set "RC=2"
  goto end
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\tune.ps1" -Runner "%RUNNER%" -Exe "%GAME_DIR%\%TITLE_EXE%" -Console %CONSOLE% -State "%STATE%"
set "RC=%errorlevel%"
goto end

rem ---- where the game is ----
:find_game
if defined VICTORY_GAME_DIR if exist "%VICTORY_GAME_DIR%\%TITLE_EXE%" set "GAME_DIR=%VICTORY_GAME_DIR%" & set "HOW=VICTORY_GAME_DIR" & exit /b 0
set "LAST="
if exist "%REMEMBER%" set /p "LAST=" < "%REMEMBER%"
if defined LAST if exist "%LAST%\%TITLE_EXE%" set "GAME_DIR=%LAST%" & set "HOW=where it was last time" & exit /b 0
set "HOW=found in a usual folder"
for %%P in ("%ROOT%..\game_scarlett_master" "%ROOT%..\game") do if not defined GAME_DIR if exist "%%~fP\%TITLE_EXE%" set "GAME_DIR=%%~fP"
for %%D in (C D E F G H I J K L M N O P Q R S T U V W X Y Z) do if not defined GAME_DIR if exist "%%D:\" (
  for %%P in ("Projects\game_scarlett_master" "game_scarlett_master" "Games\game_scarlett_master") do if not defined GAME_DIR if exist "%%D:\%%~P\%TITLE_EXE%" set "GAME_DIR=%%D:\%%~P"
)
if defined GAME_DIR exit /b 0
echo == looking for %TITLE_EXE% three folders deep on every drive
set "HOW=found by looking through the drives"
for %%D in (C D E F G H I J K L M N O P Q R S T U V W X Y Z) do if not defined GAME_DIR if exist "%%D:\" call :walk "%%D:"
if not defined GAME_DIR call :walk "%USERPROFILE%"
if defined GAME_DIR exit /b 0
echo == not there: searching whole drives, which can take minutes
set "HOW=found by searching whole drives"
for %%D in (C D E F G H I J K L M N O P Q R S T U V W X Y Z) do if not defined GAME_DIR if exist "%%D:\" (
  for /f "delims=" %%F in ('dir /s /b /a:-d "%%D:\%TITLE_EXE%" 2^>nul') do if not defined GAME_DIR if exist "%%~dpFshaders.rpf" set "GAME_DIR=%%~dpF"
)
exit /b 0

rem :walk <folder>  the game in a folder one, two or three levels below it
rem (a complete copy: shaders.rpf is beside the executable).
:walk
for /d %%A in ("%~1\*") do if not defined GAME_DIR if /i not "%%~nxA"=="Windows" if /i not "%%~nxA"=="Program Files" if /i not "%%~nxA"=="Program Files (x86)" if /i not "%%~nxA"=="ProgramData" (
  if exist "%%A\%TITLE_EXE%" if exist "%%A\shaders.rpf" set "GAME_DIR=%%A"
  for /d %%B in ("%%A\*") do if not defined GAME_DIR (
    if exist "%%B\%TITLE_EXE%" if exist "%%B\shaders.rpf" set "GAME_DIR=%%B"
    for /d %%C in ("%%B\*") do if not defined GAME_DIR if exist "%%C\%TITLE_EXE%" if exist "%%C\shaders.rpf" set "GAME_DIR=%%C"
  )
)
exit /b 0

rem ---- the layer's executable: the extracted release, else target\release (or target\diag) ----
:find_runner
if "%PROFILE%"=="diag" if exist "%ROOT%target\diag\victory.exe" set "RUNNER=%ROOT%target\diag\victory.exe"
if "%PROFILE%"=="diag" exit /b 0
for %%R in ("%ROOT%victory-3d-rtx-pareto-residency.exe" "%ROOT%target\release\victory.exe") do if not defined RUNNER if exist "%%~R" set "RUNNER=%%~R"
exit /b 0

:build
where cargo >nul 2>nul
if errorlevel 1 (
  echo error: the layer is not built and there is no cargo to build it. 1>&2
  echo Install Rust ^(https://rustup.rs^) and the MSVC C++ build tools with a Windows SDK, or extract the Windows release beside this file. 1>&2
  exit /b 1
)
echo == building the layer ^(cargo build --profile %PROFILE%; the first time takes a few minutes^)
pushd "%ROOT%"
if "%PROFILE%"=="diag" (cargo build --profile diag --locked -p victory --features diagnostics) else (cargo build --release --locked -p victory)
set "BUILT=%errorlevel%"
popd
if not "%BUILT%"=="0" (
  echo error: the layer does not build ^(exit %BUILT%^): read cargo's lines above. 1>&2
  exit /b 1
)
call :find_runner
exit /b 0

rem ---- the settings: the VAR=value lines of windows\recipe.env.txt, then those of the recipe
rem linux/play.sh runs with (one set before the start wins), and the shader programs left out ----
:settings
if not exist "%ROOT%linux\recipe.env.txt" (
  echo error: no linux\recipe.env.txt beside this file: the layer's settings are in it. 1>&2
  exit /b 1
)
rem The recipe's most MB of title buffers on the card (2048) was measured on a card of
rem 12 GB: unless one is set before the start, it comes from this PC's card instead.
set "OWN_CARD_MB=%VICTORY_CARD_BUFFERS_MB%"
rem What is said for Windows first, so that it wins over the same variable of the Linux recipe.
if exist "%ROOT%windows\recipe.env.txt" for /f "usebackq eol=# tokens=1* delims==" %%A in ("%ROOT%windows\recipe.env.txt") do if not defined %%A set "%%A=%%B"
for /f "usebackq eol=# tokens=1* delims==" %%A in ("%ROOT%linux\recipe.env.txt") do if not defined %%A set "%%A=%%B"
if not defined VICTORY_SKIP_PIPELINES call :skip_list
rem warn in the window (the shaders, the warm); a play's log, in its folder, is at info (:play_session).
if not defined VICTORY_LOG if not defined RUST_LOG set "VICTORY_LOG=warn" & set "LOG_OURS=1"
call :found
if not defined OWN_CARD_MB if defined CARD_MB set "VICTORY_CARD_BUFFERS_MB=%CARD_MB%"
call :trim_switches
exit /b 0

rem Spaces around a VICTORY_... value are taken out, and said: the layer compares many switches
rem with 1 or 0 as they are, and "set VICTORY_RT_RESOLVE=0 & start.cmd" leaves "0 ", which no
rem switch takes (and the recipe's value is not used, as one was set before the start).
:trim_switches
rem (No 2^>nul in the for /f: under Wine's cmd that form gave no line. VICTORY_CACHE_DIR is
rem always set by now, so set has a variable to show and nothing to say on stderr.)
for /f "tokens=1 delims==" %%A in ('set VICTORY_') do call :trim_one "%%A"
exit /b 0

:trim_one
setlocal EnableDelayedExpansion
set "NAME=%~1"
set "WAS=!%NAME%!"
set "NOW=!WAS!"
:trim_front
if defined NOW if "!NOW:~0,1!"==" " set "NOW=!NOW:~1!" & goto trim_front
:trim_back
if defined NOW if "!NOW:~-1!"==" " set "NOW=!NOW:~0,-1!" & goto trim_back
if "!NOW!"=="!WAS!" (endlocal & exit /b 0)
echo warning: %NAME% was "!WAS!", with spaces around it: taken as "!NOW!". In cmd write set "%NAME%=value", with the quotes.
endlocal & set "%NAME%=%NOW%"
exit /b 0

rem The card (CARD_MB: scripts\pc.ps1 says how) and whether the driver's pipelines are made
rem (WARMED=yes), by one PowerShell call (scripts\found.ps1); if it fails: the recipe's number,
rem and asked as not warmed.
:found
for %%V in (FOUND_KEY CARD_MB CARD_VRAM CARD_HOW CARD_NAME CARD_DRIVER CARD_COUNT WARMED) do set "%%V="
set "FRESH="
if defined DEBUG set "FRESH=-Fresh"
rem A play: the same call makes the run's folder, and writes its name (only) to session.txt.
set "NEW_SESSION="
if not defined WARM if not defined TUNE set "NEW_SESSION=-NewSession"
if exist "%STATE%\session.txt" del "%STATE%\session.txt"
powershell -NoProfile -ExecutionPolicy Bypass -File "%ROOT%scripts\found.ps1" -Runner "%RUNNER%" -Out "%STATE%\found.txt" -State "%STATE%" %FRESH% %NEW_SESSION%
set "FOUND_RC=%errorlevel%"
if defined NEW_SESSION if exist "%STATE%\session.txt" set /p "SESSION_NAME=" < "%STATE%\session.txt"
if defined SESSION_NAME if exist "%STATE%\logs\%SESSION_NAME%\" set "SESSION=%STATE%\logs\%SESSION_NAME%"
if not "%FOUND_RC%"=="0" exit /b 0
for /f "usebackq eol=# tokens=1* delims==" %%A in ("%STATE%\found.txt") do set "%%A=%%B"
if not defined CARD_MB exit /b 0
if "%CARD_HOW%"=="measured" set "CARD_HOW=measured here by start.cmd /tune"
if "%CARD_HOW%"=="rule" set "CARD_HOW=by the rule; start.cmd /tune measures"
echo == card:  "%CARD_NAME%", %CARD_VRAM% MB, driver %CARD_DRIVER%: title buffers on the card up to %CARD_MB% MB ^(%CARD_HOW%^)
set /a "CARD_COUNT+=0"
if %CARD_COUNT% GTR 1 echo warning: %CARD_COUNT% graphics cards here: the layer takes the one Windows gives first ^(Settings, System, Display, Graphics: give its exe "High performance"^).
exit /b 0

rem Ray-tracing work that nothing reads while ray tracing is off, and (unless
rem VICTORY_LINUX_REFLECTIONS=1) the reflections' tile pass.
:skip_list
set "SKIP="
if not "%VICTORY_LINUX_REFLECTIONS%"=="1" set "SKIP=,2cc4c197ee29e291"
if exist "%ROOT%linux\skip-pipelines.txt" for /f "usebackq eol=# tokens=1" %%H in ("%ROOT%linux\skip-pipelines.txt") do call set "SKIP=%%SKIP%%,%%H"
if defined SKIP set "VICTORY_SKIP_PIPELINES=%SKIP:~1%"
exit /b 0

:end
rem Started by a double click: keep the window open to read an error.
if not "%RC%"=="0" echo %CMDCMDLINE% | findstr /i /c:"%~nx0" >nul && pause
exit /b %RC%
