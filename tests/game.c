// A pretend game for testing Gaming Mode under Wine. x86_64-w64-mingw32-gcc tests/game.c -o game.exe -mwindows; game.exe borderless|maximized|window
#include <windows.h>
#include <string.h>
int WINAPI WinMain(HINSTANCE h, HINSTANCE p, LPSTR a, int s) {
  WNDCLASSA c = { .lpfnWndProc = DefWindowProcA, .hInstance = h, .lpszClassName = "Game", .hbrBackground = (HBRUSH)(COLOR_WINDOW + 1) }; RegisterClassA(&c);
  int w = GetSystemMetrics(SM_CXSCREEN), t = GetSystemMetrics(SM_CYSCREEN), full = strstr(a, "borderless") != 0;
  HWND x = CreateWindowA("Game", "Game", (full ? WS_POPUP : WS_OVERLAPPEDWINDOW) | WS_VISIBLE | (strstr(a, "maximized") ? WS_MAXIMIZE : 0), full ? 0 : 50, full ? 0 : 50, full ? w : 500, full ? t : 400, 0, 0, h, 0);
  SetForegroundWindow(x); MSG m; SetTimer(x, 1, 2500, 0); while (GetMessageA(&m, 0, 0, 0)) { if (m.message == WM_TIMER) return 0; DispatchMessageA(&m); } return 0;
}
