# Test helper: posts mouse messages to Lumen's own windows and takes screenshots. Never moves the real cursor.
param([string]$do, [string]$out, [int]$x, [int]$y, [string]$title='Lumen dock input', [int]$w=0, [int]$h=0, [int]$top=0)
Add-Type -ReferencedAssemblies System.Drawing @'
using System;using System.Runtime.InteropServices;using System.Text;
public class L{
 [DllImport("user32.dll")]public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)]public static extern IntPtr FindWindow(string c,string t);
 [DllImport("user32.dll")]public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
 [DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);
 [DllImport("user32.dll")]public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")]public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")]public static extern bool GetLastInputInfo(ref I i);
 public struct R{public int l,t,r,b;} public struct I{public uint s,t;}
 public static uint Idle(){I i=new I();i.s=8;GetLastInputInfo(ref i);return (uint)Environment.TickCount-i.t;}
}
'@
[L]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null
function Shot($f,$x,$y,$w,$h){ $b=New-Object System.Drawing.Bitmap $w,$h; $g=[System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($x,$y,0,0,$b.Size); $b.Save($f); $b.Dispose() }
function Send($t,$m,$px,$py,$wp=0){ $q=[L]::FindWindow('LumenWin',$t); $r=New-Object L+R; [L]::GetWindowRect($q,[ref]$r)|Out-Null; $lp=((($py-$r.t) -band 0xffff) -shl 16) -bor (($px-$r.l) -band 0xffff); [L]::PostMessage($q,$m,[IntPtr]$wp,[IntPtr]$lp)|Out-Null }
