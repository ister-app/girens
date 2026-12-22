using System.Runtime.InteropServices;

namespace Girens;

/// <summary>The progress Windows shows on the button of the app in the taskbar.</summary>
internal static class Taskbar
{
    [ComImport, Guid("ea1afb91-9e28-4b86-90e9-9e9f8a5eefaf"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface ITaskbarList3
    {
        // ITaskbarList
        void HrInit();
        void AddTab(nint window);
        void DeleteTab(nint window);
        void ActivateTab(nint window);
        void SetActiveAlt(nint window);
        // ITaskbarList2
        void MarkFullscreenWindow(nint window, [MarshalAs(UnmanagedType.Bool)] bool fullscreen);
        // ITaskbarList3
        void SetProgressValue(nint window, ulong done, ulong total);
        void SetProgressState(nint window, int state);
    }

    [ComImport, Guid("56FDF344-FD6D-11d0-958A-006097C9A090"), ClassInterface(ClassInterfaceType.None)]
    private class TaskbarList;

    private const int None = 0;
    private const int Indeterminate = 1;
    private const int Normal = 2;

    private static ITaskbarList3? list;

    private static void Do(Action<ITaskbarList3> what)
    {
        try
        {
            if (list == null)
            {
                list = (ITaskbarList3)new TaskbarList();
                list.HrInit();
            }
            what(list);
        }
        catch (Exception failure)
        {
            // No taskbar, as in a session without a shell: nothing to show it on.
            Log.Write($"The taskbar shows no progress: {failure.Message}");
        }
    }

    public static void Clear(nint window) => Do(taskbar => taskbar.SetProgressState(window, None));

    public static void Busy(nint window) => Do(taskbar => taskbar.SetProgressState(window, Indeterminate));

    public static void Show(nint window, double fraction) => Do(taskbar =>
    {
        taskbar.SetProgressState(window, Normal);
        taskbar.SetProgressValue(window, (ulong)(Math.Clamp(fraction, 0, 1) * 1000), 1000);
    });
}
