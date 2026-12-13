using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Threading;

public static class SelectionProbe {
    [StructLayout(LayoutKind.Sequential)]
    struct Rect { public int left, top, right, bottom; }
    [StructLayout(LayoutKind.Sequential)]
    struct Gui {
        public int size, flags;
        public IntPtr active, focus, capture, menu, move, caret;
        public Rect rect;
    }
    [DllImport("user32")] static extern bool GetWindowRect(IntPtr w, out Rect r);
    [DllImport("user32")] static extern bool GetGUIThreadInfo(uint tid, ref Gui info);
    [DllImport("user32")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32")] static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32")] static extern bool BringWindowToTop(IntPtr w);
    [DllImport("user32")] static extern bool PostMessage(IntPtr w, uint msg, int key, int data);
    [DllImport("user32")] static extern IntPtr GetDC(IntPtr w);
    [DllImport("user32")] static extern int ReleaseDC(IntPtr w, IntPtr dc);
    [DllImport("gdi32")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32")] static extern IntPtr CreateCompatibleBitmap(IntPtr dc,int x,int y);
    [DllImport("gdi32")] static extern IntPtr SelectObject(IntPtr dc,IntPtr obj);
    [DllImport("gdi32")] static extern bool DeleteObject(IntPtr obj);
    [DllImport("gdi32")] static extern bool DeleteDC(IntPtr dc);
    [DllImport("gdi32")] static extern int GetBitmapBits(IntPtr bitmap,int bytes,[Out] int[] data);
    [DllImport("gdi32")] static extern bool BitBlt(IntPtr dst,int x,int y,int width,int height,IntPtr src,int a,int b,int op);

    static void Arrow(IntPtr window, int key) {
        var gui = new Gui {size = Marshal.SizeOf<Gui>()};
        if (!GetGUIThreadInfo(0,ref gui) || GetForegroundWindow()!=window || gui.active!=window ||
            gui.focus==IntPtr.Zero) throw new Exception($"Fixture window lost focus: target {window}, foreground {GetForegroundWindow()}, active {gui.active}, focus {gui.focus}");
        int data = (key==40 ? 0x01500001 : 0x01480001);
        if (!PostMessage(gui.focus,256,key,data) ||
            !PostMessage(gui.focus,257,key,data | unchecked((int)0xc0000000)))
            throw new Exception("Key dispatch failed");
    }

    public static string Measure(IntPtr window, int samples) {
        BringWindowToTop(window);
        SetForegroundWindow(window);
        Thread.Sleep(500);
        if (!GetWindowRect(window,out var rect)) throw new Exception("No bounds");
        int x=rect.left+(rect.right-rect.left)/2, y=rect.top+100;
        int height=rect.bottom-y-60;
        if (height<100) throw new Exception("Window too small");
        var screen=GetDC(IntPtr.Zero);
        var dc=CreateCompatibleDC(screen);
        var bitmap=CreateCompatibleBitmap(screen,8,height);
        var old=SelectObject(dc,bitmap);
        try {
            int[] Capture() {
                var data=new int[8*height];
                if (!BitBlt(dc,0,0,8,height,screen,x,y,0x00cc0020) ||
                    GetBitmapBits(bitmap,data.Length*4,data)!=data.Length*4)
                    throw new Exception("Desktop readback failed");
                return data;
            }
            for(int i=0;i<3;i++){
                Arrow(window,40);
                Thread.Sleep(500);
            }
            var a=Capture();
            Arrow(window,40);
            Thread.Sleep(350);
            var b=Capture();
            int changed=0;
            for(int i=0;i<a.Length;i++) if(a[i]!=b[i]) changed++;
            if(changed<64) throw new Exception("No distinct selection bands");
            var times=new double[samples];
            for(int n=0;n<samples;n++) {
                var target=n%2==0 ? a : b;
                var timer=Stopwatch.StartNew();
                Arrow(window,n%2==0 ? 38 : 40);
                while(true) {
                    var data=Capture();
                    int hits=0;
                    for(int i=0;i<data.Length;i++)
                        if(a[i]!=b[i] && target[i]==data[i]) hits++;
                    if(hits>=changed*0.9) break;
                    if(timer.ElapsedMilliseconds>1500)
                        throw new Exception($"Selection did not match at sample {n} ({hits}/{changed})");
                }
                times[n]=timer.Elapsed.TotalMilliseconds;
                Thread.Sleep(120);
            }
            Array.Sort(times);
            return $"samples={samples} pixels={changed} median_ms={times[(samples-1)/2]} p99_ms={times[(int)Math.Ceiling(samples*0.99)-1]} max_ms={times[samples-1]}";
        } finally {
            SelectObject(dc,old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            ReleaseDC(IntPtr.Zero,screen);
        }
    }
}
