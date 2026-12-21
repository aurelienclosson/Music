#include "win32_window.h"

#include <dwmapi.h>
#include <windowsx.h>
#include <flutter_windows.h>

#include <algorithm>

#include "resource.h"

namespace {

// DWMWA_USE_IMMERSIVE_DARK_MODE (20), DWMWA_WINDOW_CORNER_PREFERENCE (33),
// and DWMWCP_ROUND (2) numeric values work across both Windows 10 and 11 SDKs.
constexpr DWORD kDwmwaUseImmersiveDarkMode = 20;
constexpr DWORD kDwmwaWindowCornerPreference = 33;
constexpr DWORD kDwmwcpRound = 2;

constexpr int kDefaultWidthLogical = 1280;
constexpr int kDefaultHeightLogical = 800;
constexpr int kMinWidthLogical = 860;
constexpr int kMinHeightLogical = 540;
constexpr int kMiniWidthLogical = 372;
constexpr int kMiniHeightLogical = 128;
constexpr int kResizeBorderLogical = 6;
constexpr int kWorkAreaMarginLogical = 32;
constexpr int kMiniSnapMarginLogical = 24;

constexpr const wchar_t kWindowClassName[] = L"FLUTTER_RUNNER_WIN32_WINDOW";
constexpr const wchar_t kChildHostProp[] = L"SeaowWin32Host";
constexpr const wchar_t kChildPrevProcProp[] = L"SeaowChildPrevProc";

constexpr const wchar_t kGetPreferredBrightnessRegKey[] =
    L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
constexpr const wchar_t kGetPreferredBrightnessRegValue[] =
    L"AppsUseLightTheme";

static int g_active_window_count = 0;

using EnableNonClientDpiScaling = BOOL __stdcall(HWND hwnd);

UINT SafeDpiForWindow(HWND hwnd) {
  const UINT dpi = (hwnd != nullptr) ? ::FlutterDesktopGetDpiForHWND(hwnd) : 96;
  return dpi == 0 ? 96 : dpi;
}

UINT SafeDpiForMonitor(HMONITOR monitor) {
  const UINT dpi =
      (monitor != nullptr) ? ::FlutterDesktopGetDpiForMonitor(monitor) : 96;
  return dpi == 0 ? 96 : dpi;
}

int ScaleLogical(int logical, UINT dpi) {
  return ::MulDiv(logical, static_cast<int>(dpi), 96);
}

void EnableFullDpiSupportIfAvailable(HWND hwnd) {
  HMODULE user32_module = ::LoadLibraryW(L"User32.dll");
  if (user32_module == nullptr) {
    return;
  }
  auto enable_non_client_dpi_scaling =
      reinterpret_cast<EnableNonClientDpiScaling*>(
          ::GetProcAddress(user32_module, "EnableNonClientDpiScaling"));
  if (enable_non_client_dpi_scaling != nullptr) {
    static_cast<void>(enable_non_client_dpi_scaling(hwnd));
  }
  ::FreeLibrary(user32_module);
}

}  // namespace

class WindowClassRegistrar {
 public:
  ~WindowClassRegistrar() = default;

  static WindowClassRegistrar* GetInstance() {
    if (!instance_) {
      instance_ = new WindowClassRegistrar();
    }
    return instance_;
  }

  const wchar_t* GetWindowClass();
  void UnregisterWindowClass();

 private:
  WindowClassRegistrar() = default;

  static WindowClassRegistrar* instance_;
  bool class_registered_ = false;
};

WindowClassRegistrar* WindowClassRegistrar::instance_ = nullptr;

const wchar_t* WindowClassRegistrar::GetWindowClass() {
  if (!class_registered_) {
    WNDCLASSW window_class{};
    window_class.hCursor = ::LoadCursorW(nullptr, IDC_ARROW);
    window_class.lpszClassName = kWindowClassName;
    window_class.style = CS_HREDRAW | CS_VREDRAW;
    window_class.cbClsExtra = 0;
    window_class.cbWndExtra = 0;
    window_class.hInstance = ::GetModuleHandleW(nullptr);
    window_class.hIcon =
        ::LoadIconW(window_class.hInstance, MAKEINTRESOURCEW(IDI_APP_ICON));
    window_class.hbrBackground = nullptr;
    window_class.lpszMenuName = nullptr;
    window_class.lpfnWndProc = Win32Window::WndProc;
    ::RegisterClassW(&window_class);
    class_registered_ = true;
  }
  return kWindowClassName;
}

void WindowClassRegistrar::UnregisterWindowClass() {
  ::UnregisterClassW(kWindowClassName, nullptr);
  class_registered_ = false;
}

Win32Window::Win32Window() {
  ++g_active_window_count;
}

Win32Window::~Win32Window() {
  --g_active_window_count;
  Destroy();
}

bool Win32Window::Create(const std::wstring& title,
                         const Point& origin,
                         const Size& size) {
  Destroy();

  const wchar_t* window_class =
      WindowClassRegistrar::GetInstance()->GetWindowClass();

  const POINT primary_pt = {0, 0};
  HMONITOR monitor = ::MonitorFromPoint(primary_pt, MONITOR_DEFAULTTOPRIMARY);
  MONITORINFO mi{};
  mi.cbSize = sizeof(MONITORINFO);
  const bool has_monitor_info =
      (monitor != nullptr && ::GetMonitorInfoW(monitor, &mi) != FALSE);
  const UINT dpi = SafeDpiForMonitor(monitor);

  int win_w = ScaleLogical(static_cast<int>(size.width), dpi);
  int win_h = ScaleLogical(static_cast<int>(size.height), dpi);
  int win_x = ScaleLogical(static_cast<int>(origin.x), dpi);
  int win_y = ScaleLogical(static_cast<int>(origin.y), dpi);

  if (has_monitor_info) {
    const int work_w = static_cast<int>(mi.rcWork.right - mi.rcWork.left);
    const int work_h = static_cast<int>(mi.rcWork.bottom - mi.rcWork.top);
    const int margin = ScaleLogical(kWorkAreaMarginLogical, dpi);
    const int max_w = (work_w > margin) ? (work_w - margin) : work_w;
    const int max_h = (work_h > margin) ? (work_h - margin) : work_h;
    win_w = std::min(win_w, std::max(1, max_w));
    win_h = std::min(win_h, std::max(1, max_h));
    win_x = static_cast<int>(mi.rcWork.left) + (work_w - win_w) / 2;
    win_y = static_cast<int>(mi.rcWork.top) + (work_h - win_h) / 2;
  }

  HWND window = ::CreateWindowW(
      window_class, title.c_str(), WS_OVERLAPPEDWINDOW, win_x, win_y, win_w,
      win_h, nullptr, nullptr, ::GetModuleHandleW(nullptr), this);

  if (window == nullptr) {
    return false;
  }

  UpdateTheme(window);
  ApplyWindowFrameAttributes(window);
  // Trigger WM_NCCALCSIZE before OnCreate() queries GetClientArea().
  ::SetWindowPos(window, nullptr, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE |
                     SWP_FRAMECHANGED);

  return OnCreate();
}

bool Win32Window::Show() {
  if (window_handle_ == nullptr) {
    return false;
  }
  return ::ShowWindow(window_handle_, SW_SHOWNORMAL) != FALSE;
}

void Win32Window::ShowMinimized() {
  if (window_handle_ != nullptr) {
    ::ShowWindow(window_handle_, SW_SHOWMINNOACTIVE);
  }
}

void Win32Window::MinimizeWindow() {
  if (window_handle_ != nullptr) {
    ::ShowWindow(window_handle_, SW_MINIMIZE);
  }
}

void Win32Window::ToggleMaximizeWindow() {
  if (window_handle_ == nullptr || mini_mode_) {
    return;
  }
  const int cmd =
      (::IsZoomed(window_handle_) != FALSE) ? SW_RESTORE : SW_MAXIMIZE;
  ::ShowWindow(window_handle_, cmd);
}

bool Win32Window::IsWindowMaximized() const {
  return window_handle_ != nullptr && ::IsZoomed(window_handle_) != FALSE;
}

void Win32Window::HideWindow() {
  if (window_handle_ != nullptr) {
    ::ShowWindow(window_handle_, SW_HIDE);
  }
}

void Win32Window::SetAlwaysOnTop(bool enabled) {
  if (window_handle_ == nullptr) {
    return;
  }
  HWND insert_after = enabled ? HWND_TOPMOST : HWND_NOTOPMOST;
  ::SetWindowPos(window_handle_, insert_after, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
}

void Win32Window::SetMiniMode(bool enabled, bool always_on_top) {
  if (window_handle_ == nullptr) {
    return;
  }

  if (enabled) {
    if (mini_mode_) {
      SetAlwaysOnTop(always_on_top);
      return;
    }

    saved_placement_ = {};
    saved_placement_.length = sizeof(WINDOWPLACEMENT);
    has_saved_placement_ =
        (::GetWindowPlacement(window_handle_, &saved_placement_) != FALSE);
    was_maximized_ = (::IsZoomed(window_handle_) != FALSE);

    // Unmaximize strictly BEFORE locking dimensions and stripping thickframe.
    if (was_maximized_) {
      ::ShowWindow(window_handle_, SW_RESTORE);
    }

    mini_mode_ = true;
    LONG_PTR style = ::GetWindowLongPtrW(window_handle_, GWL_STYLE);
    style &= ~static_cast<LONG_PTR>(WS_THICKFRAME | WS_MAXIMIZEBOX);
    ::SetWindowLongPtrW(window_handle_, GWL_STYLE, style);

    const UINT dpi = SafeDpiForWindow(window_handle_);
    const int w_px = ScaleLogical(kMiniWidthLogical, dpi);
    const int h_px = ScaleLogical(kMiniHeightLogical, dpi);
    int x_px = 0;
    int y_px = 0;

    HMONITOR monitor =
        ::MonitorFromWindow(window_handle_, MONITOR_DEFAULTTONEAREST);
    MONITORINFO mi{};
    mi.cbSize = sizeof(MONITORINFO);
    if (monitor != nullptr && ::GetMonitorInfoW(monitor, &mi) != FALSE) {
      const int min_x = static_cast<int>(mi.rcWork.left);
      const int min_y = static_cast<int>(mi.rcWork.top);
      const int max_x = std::max(min_x, static_cast<int>(mi.rcWork.right) - w_px);
      const int max_y =
          std::max(min_y, static_cast<int>(mi.rcWork.bottom) - h_px);
      if (has_saved_mini_pos_) {
        x_px = std::clamp(static_cast<int>(saved_mini_pos_.x), min_x, max_x);
        y_px = std::clamp(static_cast<int>(saved_mini_pos_.y), min_y, max_y);
      } else {
        const int margin = ScaleLogical(kMiniSnapMarginLogical, dpi);
        x_px = std::clamp(static_cast<int>(mi.rcWork.right) - w_px - margin,
                          min_x, max_x);
        y_px = std::clamp(static_cast<int>(mi.rcWork.bottom) - h_px - margin,
                          min_y, max_y);
      }
    }

    HWND insert_after = always_on_top ? HWND_TOPMOST : HWND_NOTOPMOST;
    ::SetWindowPos(window_handle_, insert_after, x_px, y_px, w_px, h_px,
                   SWP_SHOWWINDOW | SWP_FRAMECHANGED);
    ApplyWindowFrameAttributes(window_handle_);
    return;
  }

  if (!mini_mode_) {
    SetAlwaysOnTop(false);
    return;
  }

  RECT current_rc{};
  if (::GetWindowRect(window_handle_, &current_rc) != FALSE) {
    saved_mini_pos_.x = current_rc.left;
    saved_mini_pos_.y = current_rc.top;
    has_saved_mini_pos_ = true;
  }

  mini_mode_ = false;
  LONG_PTR style = ::GetWindowLongPtrW(window_handle_, GWL_STYLE);
  style |= static_cast<LONG_PTR>(WS_THICKFRAME | WS_MAXIMIZEBOX);
  ::SetWindowLongPtrW(window_handle_, GWL_STYLE, style);

  ::SetWindowPos(window_handle_, HWND_NOTOPMOST, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED);

  if (has_saved_placement_) {
    WINDOWPLACEMENT restore = saved_placement_;
    restore.showCmd = was_maximized_ ? SW_MAXIMIZE : SW_SHOWNORMAL;
    ::SetWindowPlacement(window_handle_, &restore);
  } else {
    const UINT dpi = SafeDpiForWindow(window_handle_);
    const int w_px = ScaleLogical(kDefaultWidthLogical, dpi);
    const int h_px = ScaleLogical(kDefaultHeightLogical, dpi);
    ::SetWindowPos(window_handle_, HWND_NOTOPMOST, 0, 0, w_px, h_px,
                   SWP_NOMOVE | SWP_SHOWWINDOW | SWP_FRAMECHANGED);
  }

  ::SetWindowPos(window_handle_, nullptr, 0, 0, 0, 0,
                 SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
  ApplyWindowFrameAttributes(window_handle_);
}

void Win32Window::ShowAndFocus() {
  if (window_handle_ == nullptr) {
    return;
  }
  if (::IsIconic(window_handle_) != FALSE) {
    ::ShowWindow(window_handle_, SW_RESTORE);
  } else {
    ::ShowWindow(window_handle_, SW_SHOW);
  }
  ::BringWindowToTop(window_handle_);
  ::SetForegroundWindow(window_handle_);
  if (child_content_ != nullptr) {
    ::SetFocus(child_content_);
  }
}

// static
LRESULT CALLBACK Win32Window::WndProc(HWND const window,
                                      UINT const message,
                                      WPARAM const wparam,
                                      LPARAM const lparam) noexcept {
  if (message == WM_NCCREATE) {
    auto* window_struct = reinterpret_cast<CREATESTRUCTW*>(lparam);
    ::SetWindowLongPtrW(
        window, GWLP_USERDATA,
        reinterpret_cast<LONG_PTR>(window_struct->lpCreateParams));

    auto* that = static_cast<Win32Window*>(window_struct->lpCreateParams);
    EnableFullDpiSupportIfAvailable(window);
    that->window_handle_ = window;
  } else if (Win32Window* that = GetThisFromHandle(window)) {
    return that->MessageHandler(window, message, wparam, lparam);
  }

  return ::DefWindowProcW(window, message, wparam, lparam);
}

// static
LRESULT CALLBACK Win32Window::ChildWndProc(HWND const window,
                                           UINT const message,
                                           WPARAM const wparam,
                                           LPARAM const lparam) noexcept {
  auto prev_proc = reinterpret_cast<WNDPROC>(
      ::GetPropW(window, kChildPrevProcProp));
  if (message == WM_NCHITTEST) {
    auto* host = static_cast<Win32Window*>(::GetPropW(window, kChildHostProp));
    if (host != nullptr && host->GetHandle() != nullptr &&
        host->HitTestResizeBorder(host->GetHandle(), lparam) != HTCLIENT) {
      return HTTRANSPARENT;
    }
  } else if (message == WM_NCDESTROY) {
    if (prev_proc != nullptr) {
      ::SetWindowLongPtrW(window, GWLP_WNDPROC,
                          reinterpret_cast<LONG_PTR>(prev_proc));
    }
    ::RemovePropW(window, kChildHostProp);
    ::RemovePropW(window, kChildPrevProcProp);
  }

  if (prev_proc != nullptr) {
    return ::CallWindowProcW(prev_proc, window, message, wparam, lparam);
  }
  return ::DefWindowProcW(window, message, wparam, lparam);
}

LRESULT Win32Window::HitTestResizeBorder(HWND hwnd, LPARAM lparam) const {
  if (hwnd == nullptr || mini_mode_ || ::IsZoomed(hwnd) != FALSE) {
    return HTCLIENT;
  }
  RECT rc{};
  if (::GetWindowRect(hwnd, &rc) == FALSE) {
    return HTCLIENT;
  }
  const int border = ScaleLogical(kResizeBorderLogical, SafeDpiForWindow(hwnd));
  const int x = GET_X_LPARAM(lparam);
  const int y = GET_Y_LPARAM(lparam);

  const bool left = x >= rc.left && x < rc.left + border;
  const bool right = x <= rc.right && x > rc.right - border;
  const bool top = y >= rc.top && y < rc.top + border;
  const bool bottom = y <= rc.bottom && y > rc.bottom - border;

  if (top && left) {
    return HTTOPLEFT;
  }
  if (top && right) {
    return HTTOPRIGHT;
  }
  if (bottom && left) {
    return HTBOTTOMLEFT;
  }
  if (bottom && right) {
    return HTBOTTOMRIGHT;
  }
  if (left) {
    return HTLEFT;
  }
  if (right) {
    return HTRIGHT;
  }
  if (top) {
    return HTTOP;
  }
  if (bottom) {
    return HTBOTTOM;
  }
  return HTCLIENT;
}

LRESULT Win32Window::MessageHandler(HWND hwnd,
                                    UINT const message,
                                    WPARAM const wparam,
                                    LPARAM const lparam) noexcept {
  switch (message) {
    case WM_DESTROY:
      window_handle_ = nullptr;
      Destroy();
      if (quit_on_close_) {
        ::PostQuitMessage(0);
      }
      return 0;

    case WM_NCCALCSIZE: {
      if (wparam == TRUE) {
        auto* params = reinterpret_cast<NCCALCSIZE_PARAMS*>(lparam);
        if (params != nullptr && ::IsZoomed(hwnd) != FALSE) {
          HMONITOR monitor =
              ::MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
          MONITORINFO mi{};
          mi.cbSize = sizeof(MONITORINFO);
          if (monitor != nullptr && ::GetMonitorInfoW(monitor, &mi) != FALSE) {
            params->rgrc[0] = mi.rcWork;
          }
        }
        return 0;
      }
      return 0;
    }

    case WM_NCACTIVATE:
      if (::IsIconic(hwnd) == FALSE) {
        return ::DefWindowProcW(hwnd, WM_NCACTIVATE, wparam, -1);
      }
      break;

    case WM_ERASEBKGND:
      return 1;

    case WM_DWMCOMPOSITIONCHANGED:
      ApplyWindowFrameAttributes(hwnd);
      return 0;

    case WM_NCHITTEST:
      return HitTestResizeBorder(hwnd, lparam);

    case WM_GETMINMAXINFO: {
      auto* mmi = reinterpret_cast<MINMAXINFO*>(lparam);
      if (mmi != nullptr) {
        const UINT dpi = SafeDpiForWindow(hwnd);
        if (mini_mode_) {
          const LONG w_px =
              static_cast<LONG>(ScaleLogical(kMiniWidthLogical, dpi));
          const LONG h_px =
              static_cast<LONG>(ScaleLogical(kMiniHeightLogical, dpi));
          mmi->ptMinTrackSize.x = w_px;
          mmi->ptMinTrackSize.y = h_px;
          mmi->ptMaxTrackSize.x = w_px;
          mmi->ptMaxTrackSize.y = h_px;
        } else {
          mmi->ptMinTrackSize.x =
              static_cast<LONG>(ScaleLogical(kMinWidthLogical, dpi));
          mmi->ptMinTrackSize.y =
              static_cast<LONG>(ScaleLogical(kMinHeightLogical, dpi));
        }
      }
      return 0;
    }

    case WM_SYSCOMMAND:
      if (mini_mode_ && ((wparam & 0xFFF0u) == SC_MAXIMIZE)) {
        return 0;
      }
      break;

    case WM_DPICHANGED: {
      auto* new_rect = reinterpret_cast<RECT*>(lparam);
      if (new_rect != nullptr) {
        LONG new_w = new_rect->right - new_rect->left;
        LONG new_h = new_rect->bottom - new_rect->top;
        if (mini_mode_) {
          const UINT new_dpi = HIWORD(wparam);
          const UINT effective_dpi = new_dpi == 0 ? 96 : new_dpi;
          new_w =
              static_cast<LONG>(ScaleLogical(kMiniWidthLogical, effective_dpi));
          new_h = static_cast<LONG>(
              ScaleLogical(kMiniHeightLogical, effective_dpi));
        }
        ::SetWindowPos(hwnd, nullptr, new_rect->left, new_rect->top,
                       static_cast<int>(new_w), static_cast<int>(new_h),
                       SWP_NOZORDER | SWP_NOACTIVATE);
      }
      return 0;
    }

    case WM_SIZE: {
      RECT rect = GetClientArea();
      if (child_content_ != nullptr) {
        ::MoveWindow(child_content_, rect.left, rect.top,
                     rect.right - rect.left, rect.bottom - rect.top, TRUE);
      }
      return 0;
    }

    case WM_ACTIVATE:
      if (child_content_ != nullptr) {
        ::SetFocus(child_content_);
      }
      return 0;

    case WM_DWMCOLORIZATIONCOLORCHANGED:
      UpdateTheme(hwnd);
      return 0;
  }

  return ::DefWindowProcW(window_handle_, message, wparam, lparam);
}

void Win32Window::Destroy() {
  OnDestroy();
  DetachChildSubclass();

  if (window_handle_ != nullptr) {
    ::DestroyWindow(window_handle_);
    window_handle_ = nullptr;
  }
  if (g_active_window_count == 0) {
    WindowClassRegistrar::GetInstance()->UnregisterWindowClass();
  }
}

Win32Window* Win32Window::GetThisFromHandle(HWND const window) noexcept {
  return reinterpret_cast<Win32Window*>(
      ::GetWindowLongPtrW(window, GWLP_USERDATA));
}

void Win32Window::SetChildContent(HWND content) {
  DetachChildSubclass();
  child_content_ = content;
  if (child_content_ == nullptr || window_handle_ == nullptr) {
    return;
  }

  ::SetParent(child_content_, window_handle_);
  RECT frame = GetClientArea();
  ::MoveWindow(child_content_, frame.left, frame.top,
               frame.right - frame.left, frame.bottom - frame.top, TRUE);

  // Use window properties instead of GWLP_USERDATA (owned by Flutter engine).
  ::SetPropW(child_content_, kChildHostProp, static_cast<HANDLE>(this));
  LONG_PTR prev_proc = ::SetWindowLongPtrW(
      child_content_, GWLP_WNDPROC,
      reinterpret_cast<LONG_PTR>(&Win32Window::ChildWndProc));
  ::SetPropW(child_content_, kChildPrevProcProp,
             reinterpret_cast<HANDLE>(prev_proc));

  ::SetFocus(child_content_);
}

void Win32Window::DetachChildSubclass() {
  if (child_content_ == nullptr) {
    return;
  }
  if (::IsWindow(child_content_) != FALSE) {
    auto prev_proc = reinterpret_cast<WNDPROC>(
        ::GetPropW(child_content_, kChildPrevProcProp));
    if (prev_proc != nullptr) {
      ::SetWindowLongPtrW(child_content_, GWLP_WNDPROC,
                          reinterpret_cast<LONG_PTR>(prev_proc));
    }
    ::RemovePropW(child_content_, kChildHostProp);
    ::RemovePropW(child_content_, kChildPrevProcProp);
  }
  child_content_ = nullptr;
}

RECT Win32Window::GetClientArea() const {
  RECT frame{};
  if (window_handle_ != nullptr) {
    ::GetClientRect(window_handle_, &frame);
  }
  return frame;
}

HWND Win32Window::GetHandle() const {
  return window_handle_;
}

void Win32Window::SetQuitOnClose(bool quit_on_close) {
  quit_on_close_ = quit_on_close;
}

bool Win32Window::OnCreate() {
  return true;
}

void Win32Window::OnDestroy() {}

void Win32Window::UpdateTheme(HWND const window) {
  DWORD light_mode = 0;
  DWORD light_mode_size = sizeof(light_mode);
  const LSTATUS result = ::RegGetValueW(
      HKEY_CURRENT_USER, kGetPreferredBrightnessRegKey,
      kGetPreferredBrightnessRegValue, RRF_RT_REG_DWORD, nullptr, &light_mode,
      &light_mode_size);

  if (result == ERROR_SUCCESS) {
    BOOL enable_dark_mode = (light_mode == 0) ? TRUE : FALSE;
    static_cast<void>(::DwmSetWindowAttribute(
        window, kDwmwaUseImmersiveDarkMode, &enable_dark_mode,
        sizeof(enable_dark_mode)));
  }
}

void Win32Window::ApplyWindowFrameAttributes(HWND const window) {
  if (window == nullptr) {
    return;
  }
  // Request native Windows 11 rounded corners (no-op on Windows 10).
  const DWORD corner_pref = kDwmwcpRound;
  static_cast<void>(::DwmSetWindowAttribute(
      window, kDwmwaWindowCornerPreference, &corner_pref, sizeof(corner_pref)));

  // Bottom 1px frame extension restores subtle outer drop shadow without
  // introducing a top-edge white glass hairline.
  const MARGINS shadow_margins = {0, 0, 0, 1};
  static_cast<void>(::DwmExtendFrameIntoClientArea(window, &shadow_margins));
}
