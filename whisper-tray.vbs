' Whisper tray hidden launcher.
' Starts whisper-tray.ps1 with no visible console window. Use the tray icon to
' open logs, restart, or stop Whisper Screen Tools.
Option Explicit
Dim sh, fso, here, ps1
Set sh = CreateObject("WScript.Shell")
Set fso = CreateObject("Scripting.FileSystemObject")
here = fso.GetParentFolderName(WScript.ScriptFullName)
ps1 = here & "\whisper-tray.ps1"
' 0 = hidden window, False = do not wait.
sh.Run "powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File """ & ps1 & """", 0, False
