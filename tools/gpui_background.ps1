# FileCat GPUI 后台离屏验证辅助（仅测试工具，不参与应用打包）
# 用法： . .\tools\gpui_background.ps1
#   $s = Start-FcBg (Resolve-Path 'dist\gpui\FileCat-gpui-debug.exe').Path 'workspace' $fixtureRoot $isolatedDataRoot $true
#   Shot-Fc $s.Hwnd 'dist\gpui\evidence.png'; Click-Fc $s.Hwnd 1620 153; Stop-Fc $s
# 安全约束：
# - GPUI 进程以 NO_ACTIVATE=1 + HIDDEN=1 启动（focus:false, show:false），并使用 -WindowStyle Hidden
#   避免调试 exe 的控制台/WT 抢前台。
# - 找到主窗口后设置 WS_EX_NOACTIVATE(0x08000000)，SetWindowPos 移到 (12000,12000) 不激活，
#   ShowWindow(SW_SHOWNOACTIVATE=4)；PrintWindow(PW_RENDERFULLCONTENT) 仅绘制到内存位图。
# - 只 PostMessage 鼠标到该离屏窗口；勿 SetForegroundWindow/SendInput/keybd_event。
# - 始终用独立临时 NAMECAT_LOG_DIR/夹具/配置；验证后 Stop-Fc 停止进程。隐藏但从未 Show 的窗口
#   PrintWindow 是黑图（已实测 1875x1055 全黑），这是本工具需要移屏后 SW_SHOWNOACTIVATE 的原因。
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Collections.Generic;
public class FCBG { [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT r); [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags); [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x,int y,int cx,int cy,uint flags); [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int cmd); [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam); public delegate bool EnumProc(IntPtr h, IntPtr l); [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l); [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid); public static List<IntPtr> ForPid(uint target){var l=new List<IntPtr>(); EnumWindows((h,x)=>{uint p; GetWindowThreadProcessId(h,out p); if(p==target) l.Add(h); return true;}, IntPtr.Zero); return l;} public struct RECT { public int L,T,R,B; } }
"@
Add-Type @"
using System; using System.Runtime.InteropServices;
public class FCNoAct { [DllImport("user32.dll",EntryPoint="GetWindowLongPtrW")] public static extern IntPtr GetWindowLongPtr(IntPtr h,int idx); [DllImport("user32.dll",EntryPoint="SetWindowLongPtrW")] public static extern IntPtr SetWindowLongPtr(IntPtr h,int idx,IntPtr val); [DllImport("user32.dll",EntryPoint="GetWindowLongW")] public static extern int GetWindowLong(IntPtr h,int idx); [DllImport("user32.dll",EntryPoint="SetWindowLongW")] public static extern int SetWindowLong(IntPtr h,int idx,int val); }
"@
[FCBG]::SetProcessDPIAware()|Out-Null
function Start-FcBg([string]$exe,[string]$page,[string]$root,[string]$data,[bool]$autoscan=$false){
  if($autoscan){$env:FILECAT_GPUI_AUTOSCAN='1'}else{Remove-Item Env:FILECAT_GPUI_AUTOSCAN -ErrorAction SilentlyContinue}
  $env:FILECAT_GPUI_NO_ACTIVATE='1'; $env:FILECAT_GPUI_HIDDEN='1'; Remove-Item Env:FILECAT_GPUI_OFFSCREEN -ErrorAction SilentlyContinue
  $env:FILECAT_GPUI_START_PAGE=$page; if($root){$env:FILECAT_GPUI_START_ROOT=$root}else{Remove-Item Env:FILECAT_GPUI_START_ROOT -ErrorAction SilentlyContinue}; $env:NAMECAT_LOG_DIR=$data
  $err=Join-Path $env:TEMP ('fc_bg_'+[guid]::NewGuid().ToString('N').Substring(0,8)+'.log')
  $p=Start-Process -FilePath $exe -PassThru -WindowStyle Hidden -RedirectStandardError $err; Start-Sleep -Seconds 4; $p.Refresh()
  $main=[IntPtr]::Zero; $best=0; foreach($h in [FCBG]::ForPid([uint32]$p.Id)){$r=New-Object FCBG+RECT; [FCBG]::GetWindowRect($h,[ref]$r)|Out-Null; $ww=$r.R-$r.L; if($ww -gt $best){$best=$ww;$main=$h}}
  if($main -eq [IntPtr]::Zero){throw 'main hwnd not found'}
  $ex=[FCNoAct]::GetWindowLong($main,-20); $ex=$ex -bor 0x08000000; [FCNoAct]::SetWindowLong($main,-20,$ex)|Out-Null
  if(-not [FCBG]::SetWindowPos($main,[IntPtr]::Zero,12000,12000,0,0,0x15)){throw 'move failed'}
  [FCBG]::ShowWindow($main,4)|Out-Null; Start-Sleep -Milliseconds 900
  return [pscustomobject]@{Process=$p;Hwnd=$main;Err=$err;Foreground=[FCBG]::GetForegroundWindow()}
}
function Click-Fc([IntPtr]$h,[int]$relX,[int]$relY,[int]$after=500){$cx=$relX-9; $cy=$relY-38; $lp=[IntPtr](($cy -shl 16) -bor ($cx -band 0xffff)); [FCBG]::PostMessage($h,0x0200,[IntPtr]0,$lp)|Out-Null; Start-Sleep -Milliseconds 80; [FCBG]::PostMessage($h,0x0201,[IntPtr]1,$lp)|Out-Null; Start-Sleep -Milliseconds 70; [FCBG]::PostMessage($h,0x0202,[IntPtr]0,$lp)|Out-Null; Start-Sleep -Milliseconds $after}
function Shot-Fc([IntPtr]$h,[string]$path){$r=New-Object FCBG+RECT; [FCBG]::GetWindowRect($h,[ref]$r)|Out-Null; $w=$r.R-$r.L; $hh=$r.B-$r.T; $b=New-Object System.Drawing.Bitmap($w,$hh); $g=[System.Drawing.Graphics]::FromImage($b); $hdc=$g.GetHdc(); [FCBG]::PrintWindow($h,$hdc,2)|Out-Null; $g.ReleaseHdc($hdc); $b.Save($path,[System.Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $b.Dispose()}
function Stop-Fc($s){if(-not $s.Process.HasExited){Stop-Process -Id $s.Process.Id -Force}; Get-Content $s.Err -ErrorAction SilentlyContinue | Select-Object -First 3}





