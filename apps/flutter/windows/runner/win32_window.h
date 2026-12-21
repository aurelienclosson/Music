#ifndef RUNNER_WIN32_WINDOW_H_
#define RUNNER_WIN32_WINDOW_H_

#include <windows.h>

#include <functional>
#include <memory>
#include <string>

// High DPI-aware frameless Win32 Window supporting Windows 11 rounded corners,
// native edge/corner resizing, Aero Snap, and locked 372x128 Mini-Player mode.
class Win32Window {
 public:
  struct Point {
    unsigned int x;
    unsigned int y;
    Point(unsigned int px, unsigned int py) : x(px), y(py) {}
  };

  struct Size {
    unsigned int width;
    unsigned int height;
    Size(unsigned int w, unsigned int h) : width(w), height(h) {}
  };

  Win32Window();
  virtual ~Win32Window();

  // Creates a frameless win32 window centered and clamped within the primary
  // monitor work area. Returns true if creation succeeded.
  bool Create(const std::wstring& title, const Point& origin, const Size& size);

  // Shows the window in normal state.
  bool Show();

  // Shows the window minimized without stealing focus (used by --minimized).
  void ShowMinimized();

  // Releases OS resources associated with the window.
  void Destroy();

  // Inserts |content| into the window tree and installs the non-intrusive
  // border hit-test forwarder without modifying GWLP_USERDATA.
  void SetChildContent(HWND content);

  // Removes the child border hit-test subclass before tearing down Flutter.
  void DetachChildSubclass();

  // Returns the backing top-level HWND, or nullptr after destruction.
  HWND GetHandle() const;

  // If true, destroying this window posts WM_QUIT.
  void SetQuitOnClose(bool quit_on_close);

  // Returns the current client area bounds.
  RECT GetClientArea() const;

  // Native desktop window controls bridged to Dart.
  void MinimizeWindow();
  void ToggleMaximizeWindow();
  bool IsWindowMaximized() const;
  void HideWindow();
  void SetAlwaysOnTop(bool enabled);
  void SetMiniMode(bool enabled, bool always_on_top);
  void ShowAndFocus();

 protected:
  virtual LRESULT MessageHandler(HWND window,
                                 UINT const message,
                                 WPARAM const wparam,
                                 LPARAM const lparam) noexcept;

  virtual bool OnCreate();
  virtual void OnDestroy();

 private:
  friend class WindowClassRegistrar;

  static LRESULT CALLBACK WndProc(HWND const window,
                                  UINT const message,
                                  WPARAM const wparam,
                                  LPARAM const lparam) noexcept;

  static LRESULT CALLBACK ChildWndProc(HWND const window,
                                       UINT const message,
                                       WPARAM const wparam,
                                       LPARAM const lparam) noexcept;

  static Win32Window* GetThisFromHandle(HWND const window) noexcept;
  static void UpdateTheme(HWND const window);
  static void ApplyWindowFrameAttributes(HWND const window);

  LRESULT HitTestResizeBorder(HWND hwnd, LPARAM lparam) const;

  bool quit_on_close_ = false;
  bool mini_mode_ = false;
  bool has_saved_placement_ = false;
  WINDOWPLACEMENT saved_placement_{};
  bool was_maximized_ = false;
  bool has_saved_mini_pos_ = false;
  POINT saved_mini_pos_{0, 0};

  HWND window_handle_ = nullptr;
  HWND child_content_ = nullptr;
};

#endif  // RUNNER_WIN32_WINDOW_H_
