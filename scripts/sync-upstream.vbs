Set sh = CreateObject("WScript.Shell")
sh.CurrentDirectory = "D:\Pi\SAG-Wiki"
sh.Run "cmd /c node scripts\sync-upstream.mjs", 0, True
