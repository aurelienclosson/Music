#ifndef FLUTTER_DESKTOP_WINDOW_CHANNEL_H_
#define FLUTTER_DESKTOP_WINDOW_CHANNEL_H_

#include <flutter_linux/flutter_linux.h>
#include <gtk/gtk.h>

struct DesktopWindowChannel;

// Default and constraint dimensions matching the Desktop M3 shell and Visual QA.
constexpr gint kDesktopDefaultWidth = 1440;
constexpr gint kDesktopDefaultHeight = 900;
constexpr gint kDesktopMinWidth = 860;
constexpr gint kDesktopMinHeight = 540;
constexpr gint kDesktopMiniWidth = 372;
constexpr gint kDesktopMiniHeight = 128;

// Creates and attaches the "com.seaow.music/desktop_window" MethodChannel
// and GTK3 window lifecycle/gesture hooks for `window` and `view`.
DesktopWindowChannel* desktop_window_channel_new(GApplication* app,
                                                 GtkWindow* window,
                                                 FlView* view);

// Disconnects signals, releases tray/channel resources, and frees `channel`.
void desktop_window_channel_free(DesktopWindowChannel* channel);

// Loads the executable-relative application icon onto `window` if present.
void desktop_window_apply_app_icon(GtkWindow* window);

#endif  // FLUTTER_DESKTOP_WINDOW_CHANNEL_H_
