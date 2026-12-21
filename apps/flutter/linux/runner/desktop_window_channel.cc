#include "desktop_window_channel.h"

#include <cstdint>
#include <cstring>
#include <string>

#include "linux_tray_icon.h"

namespace {

constexpr char kDesktopWindowChannelName[] = "com.seaow.music/desktop_window";

bool ReadBoolArg(FlValue* args, const char* key, bool fallback) {
  if (args == nullptr || fl_value_get_type(args) != FL_VALUE_TYPE_MAP) {
    return fallback;
  }
  FlValue* val = fl_value_lookup_string(args, key);
  if (val == nullptr || fl_value_get_type(val) != FL_VALUE_TYPE_BOOL) {
    return fallback;
  }
  return fl_value_get_bool(val);
}

std::string ReadStringArg(FlValue* args,
                          const char* key,
                          const char* fallback) {
  if (args == nullptr || fl_value_get_type(args) != FL_VALUE_TYPE_MAP) {
    return std::string(fallback);
  }
  FlValue* val = fl_value_lookup_string(args, key);
  if (val == nullptr || fl_value_get_type(val) != FL_VALUE_TYPE_STRING) {
    return std::string(fallback);
  }
  const gchar* raw = fl_value_get_string(val);
  return (raw != nullptr && raw[0] != '\0') ? std::string(raw)
                                            : std::string(fallback);
}

void RespondSuccess(FlMethodCall* method_call, FlValue* value) {
  g_autoptr(GError) error = nullptr;
  if (!fl_method_call_respond_success(method_call, value, &error)) {
    g_warning("Failed to respond on desktop_window channel: %s",
              error != nullptr ? error->message : "unknown error");
  }
}

void RespondNotImplemented(FlMethodCall* method_call) {
  g_autoptr(GError) error = nullptr;
  if (!fl_method_call_respond_not_implemented(method_call, &error)) {
    g_warning("Failed to respond not_implemented on desktop_window: %s",
              error != nullptr ? error->message : "unknown error");
  }
}

}  // namespace

struct DesktopWindowChannel {
  GApplication* app = nullptr;          // Non-owning
  GtkWindow* window = nullptr;          // Non-owning; cleared on destroy
  FlMethodChannel* channel = nullptr;   // Owning
  GtkGesture* press_gesture = nullptr;  // Owning
  LinuxTrayIcon* tray = nullptr;        // Owning

  gulong delete_event_id = 0;
  gulong window_state_event_id = 0;
  gulong window_destroy_id = 0;
  gulong press_signal_id = 0;

  bool allow_close = false;
  bool is_maximized = false;
  bool is_mini_mode = false;
  bool was_maximized_before_mini = false;
  gint saved_width = kDesktopDefaultWidth;
  gint saved_height = kDesktopDefaultHeight;
  gint saved_x = 0;
  gint saved_y = 0;
  bool has_saved_position = false;

  bool has_last_press = false;
  gint last_press_button = 1;
  gint last_press_root_x = 0;
  gint last_press_root_y = 0;
  guint32 last_press_time = GDK_CURRENT_TIME;
};

namespace {

bool QueryIsMaximized(DesktopWindowChannel* self) {
  if (self->window == nullptr) {
    return false;
  }
  if (self->is_maximized) {
    return true;
  }
  GdkWindow* gdk_win = gtk_widget_get_window(GTK_WIDGET(self->window));
  if (gdk_win == nullptr) {
    return false;
  }
  return (gdk_window_get_state(gdk_win) & GDK_WINDOW_STATE_MAXIMIZED) != 0;
}

void HandleStartDrag(DesktopWindowChannel* self) {
  if (self->window == nullptr) {
    return;
  }
  gint root_x = self->last_press_root_x;
  gint root_y = self->last_press_root_y;
  GdkDisplay* display = gtk_widget_get_display(GTK_WIDGET(self->window));
  if (display != nullptr) {
    GdkSeat* seat = gdk_display_get_default_seat(display);
    GdkDevice* pointer =
        seat != nullptr ? gdk_seat_get_pointer(seat) : nullptr;
    if (pointer != nullptr) {
      gint cur_x = 0;
      gint cur_y = 0;
      gdk_device_get_position(pointer, nullptr, &cur_x, &cur_y);
      root_x = cur_x;
      root_y = cur_y;
    }
  }
  const gint button = self->has_last_press ? self->last_press_button : 1;
  const guint32 timestamp = self->has_last_press
                                ? self->last_press_time
                                : gtk_get_current_event_time();
  gtk_window_begin_move_drag(self->window, button, root_x, root_y, timestamp);
}

void HandleSetMiniMode(DesktopWindowChannel* self, FlValue* args) {
  if (self->window == nullptr) {
    return;
  }
  const bool enabled = ReadBoolArg(args, "enabled", false);
  const bool always_on_top = ReadBoolArg(args, "alwaysOnTop", true);

  if (enabled) {
    if (self->is_mini_mode) {
      gtk_window_set_keep_above(self->window, always_on_top ? TRUE : FALSE);
      return;
    }
    const bool currently_maximized = QueryIsMaximized(self);
    self->was_maximized_before_mini = currently_maximized;
    if (!currently_maximized) {
      gint cur_w = 0;
      gint cur_h = 0;
      gtk_window_get_size(self->window, &cur_w, &cur_h);
      if (cur_w >= kDesktopMinWidth && cur_h >= kDesktopMinHeight) {
        self->saved_width = cur_w;
        self->saved_height = cur_h;
      }
      gtk_window_get_position(self->window, &self->saved_x, &self->saved_y);
      self->has_saved_position = true;
    }

    // Unmaximize strictly BEFORE shrinking and locking the mini-player frame.
    gtk_window_unmaximize(self->window);
    self->is_mini_mode = true;

    GdkGeometry mini_hints = {};
    mini_hints.min_width = kDesktopMiniWidth;
    mini_hints.min_height = kDesktopMiniHeight;
    mini_hints.max_width = kDesktopMiniWidth;
    mini_hints.max_height = kDesktopMiniHeight;

    gtk_widget_set_size_request(GTK_WIDGET(self->window), kDesktopMiniWidth,
                                kDesktopMiniHeight);
    gtk_window_set_geometry_hints(
        self->window, nullptr, &mini_hints,
        static_cast<GdkWindowHints>(GDK_HINT_MIN_SIZE | GDK_HINT_MAX_SIZE));
    gtk_window_set_default_size(self->window, kDesktopMiniWidth,
                                kDesktopMiniHeight);
    gtk_window_set_resizable(self->window, FALSE);
    gtk_window_resize(self->window, kDesktopMiniWidth, kDesktopMiniHeight);
    GdkWindow* gdk_win = gtk_widget_get_window(GTK_WIDGET(self->window));
    if (gdk_win != nullptr) {
      gdk_window_resize(gdk_win, kDesktopMiniWidth, kDesktopMiniHeight);
    }
    gtk_window_set_keep_above(self->window, always_on_top ? TRUE : FALSE);
    gtk_widget_queue_resize(GTK_WIDGET(self->window));
    return;
  }

  if (!self->is_mini_mode) {
    gtk_window_set_keep_above(self->window, FALSE);
    return;
  }

  self->is_mini_mode = false;
  GdkGeometry std_hints = {};
  std_hints.min_width = kDesktopMinWidth;
  std_hints.min_height = kDesktopMinHeight;

  gtk_widget_set_size_request(GTK_WIDGET(self->window), -1, -1);
  gtk_window_set_geometry_hints(self->window, nullptr, &std_hints,
                                GDK_HINT_MIN_SIZE);
  gtk_window_set_resizable(self->window, TRUE);
  gtk_window_set_keep_above(self->window, FALSE);

  const gint restore_w = self->saved_width >= kDesktopMinWidth
                             ? self->saved_width
                             : kDesktopDefaultWidth;
  const gint restore_h = self->saved_height >= kDesktopMinHeight
                             ? self->saved_height
                             : kDesktopDefaultHeight;
  gtk_window_set_default_size(self->window, restore_w, restore_h);
  gtk_window_resize(self->window, restore_w, restore_h);
  GdkWindow* gdk_win = gtk_widget_get_window(GTK_WIDGET(self->window));
  if (gdk_win != nullptr) {
    gdk_window_resize(gdk_win, restore_w, restore_h);
  }
  if (self->has_saved_position && !self->was_maximized_before_mini) {
    gtk_window_move(self->window, self->saved_x, self->saved_y);
  }
  if (self->was_maximized_before_mini) {
    gtk_window_maximize(self->window);
  }
  gtk_widget_queue_resize(GTK_WIDGET(self->window));
}

void OnGesturePressed(GtkGestureMultiPress* gesture,
                      gint /*n_press*/,
                      gdouble /*x*/,
                      gdouble /*y*/,
                      gpointer user_data) {
  auto* self = static_cast<DesktopWindowChannel*>(user_data);
  GdkEventSequence* seq =
      gtk_gesture_get_last_updated_sequence(GTK_GESTURE(gesture));
  const GdkEvent* event =
      gtk_gesture_get_last_event(GTK_GESTURE(gesture), seq);
  if (event != nullptr && event->type == GDK_BUTTON_PRESS) {
    self->has_last_press = true;
    self->last_press_button = static_cast<gint>(event->button.button);
    self->last_press_root_x = static_cast<gint>(event->button.x_root);
    self->last_press_root_y = static_cast<gint>(event->button.y_root);
    self->last_press_time = event->button.time;
  }
}

gboolean OnWindowDeleteEvent(GtkWidget* /*widget*/,
                             GdkEvent* /*event*/,
                             gpointer user_data) {
  auto* self = static_cast<DesktopWindowChannel*>(user_data);
  if (self->allow_close) {
    return FALSE;
  }
  if (self->channel != nullptr) {
    fl_method_channel_invoke_method(self->channel, "onCloseRequested", nullptr,
                                    nullptr, nullptr, nullptr);
  }
  return TRUE;
}

gboolean OnWindowStateEvent(GtkWidget* /*widget*/,
                            GdkEventWindowState* event,
                            gpointer user_data) {
  auto* self = static_cast<DesktopWindowChannel*>(user_data);
  const bool now_max =
      (event->new_window_state & GDK_WINDOW_STATE_MAXIMIZED) != 0;
  if (now_max != self->is_maximized) {
    self->is_maximized = now_max;
    if (self->channel != nullptr) {
      g_autoptr(FlValue) payload = fl_value_new_map();
      fl_value_set_string_take(payload, "maximized", fl_value_new_bool(now_max));
      fl_method_channel_invoke_method(self->channel, "onMaximizeChanged",
                                      payload, nullptr, nullptr, nullptr);
    }
  }
  return FALSE;
}

void OnWindowDestroy(GtkWidget* /*widget*/, gpointer user_data) {
  auto* self = static_cast<DesktopWindowChannel*>(user_data);
  if (self->press_gesture != nullptr && self->press_signal_id != 0) {
    g_signal_handler_disconnect(self->press_gesture, self->press_signal_id);
    self->press_signal_id = 0;
  }
  g_clear_object(&self->press_gesture);
  self->delete_event_id = 0;
  self->window_state_event_id = 0;
  self->window_destroy_id = 0;
  self->window = nullptr;
}

void OnMethodCall(FlMethodChannel* /*channel*/,
                  FlMethodCall* method_call,
                  gpointer user_data) {
  auto* self = static_cast<DesktopWindowChannel*>(user_data);
  const gchar* name = fl_method_call_get_name(method_call);
  FlValue* args = fl_method_call_get_args(method_call);

  if (std::strcmp(name, "getNativeHandle") == 0) {
    g_autoptr(FlValue) val = fl_value_new_int(0);
    RespondSuccess(method_call, val);
    return;
  }
  if (std::strcmp(name, "startDrag") == 0) {
    HandleStartDrag(self);
    RespondSuccess(method_call, nullptr);
    return;
  }
  if (std::strcmp(name, "minimize") == 0) {
    if (self->window != nullptr) {
      gtk_window_iconify(self->window);
    }
    RespondSuccess(method_call, nullptr);
    return;
  }
  if (std::strcmp(name, "toggleMaximize") == 0) {
    if (self->window != nullptr && !self->is_mini_mode) {
      if (QueryIsMaximized(self)) {
        gtk_window_unmaximize(self->window);
      } else {
        gtk_window_maximize(self->window);
      }
    }
    RespondSuccess(method_call, nullptr);
    return;
  }
  if (std::strcmp(name, "isMaximized") == 0) {
    g_autoptr(FlValue) val = fl_value_new_bool(QueryIsMaximized(self));
    RespondSuccess(method_call, val);
    return;
  }
  if (std::strcmp(name, "closeWindow") == 0) {
    if (self->window != nullptr) {
      gtk_widget_hide(GTK_WIDGET(self->window));
    }
    RespondSuccess(method_call, nullptr);
    return;
  }
  if (std::strcmp(name, "forceQuit") == 0) {
    self->allow_close = true;
    linux_tray_icon_disable(self->tray);
    RespondSuccess(method_call, nullptr);
    if (self->app != nullptr) {
      g_application_quit(self->app);
    }
    return;
  }
  if (std::strcmp(name, "setMiniMode") == 0) {
    HandleSetMiniMode(self, args);
    RespondSuccess(method_call, nullptr);
    return;
  }
  if (std::strcmp(name, "setAlwaysOnTop") == 0) {
    if (self->window != nullptr) {
      const bool enabled = ReadBoolArg(args, "enabled", false);
      gtk_window_set_keep_above(self->window, enabled ? TRUE : FALSE);
    }
    RespondSuccess(method_call, nullptr);
    return;
  }
  if (std::strcmp(name, "showAndFocus") == 0) {
    if (self->window != nullptr) {
      gtk_widget_show(GTK_WIDGET(self->window));
      gtk_window_deiconify(self->window);
      gtk_window_present(self->window);
    }
    RespondSuccess(method_call, nullptr);
    return;
  }
  if (std::strcmp(name, "setTrayEnabled") == 0) {
    const bool enabled = ReadBoolArg(args, "enabled", false);
    const std::string open_label = ReadStringArg(args, "openLabel", "Open");
    const std::string quit_label = ReadStringArg(args, "quitLabel", "Quit");
    const bool active = linux_tray_icon_set_enabled(self->tray, enabled,
                                                    open_label, quit_label);
    g_autoptr(FlValue) val = fl_value_new_bool(active);
    RespondSuccess(method_call, val);
    return;
  }

  RespondNotImplemented(method_call);
}

}  // namespace

void desktop_window_apply_app_icon(GtkWindow* window) {
  if (window == nullptr) {
    return;
  }
  const std::string exe_dir = linux_runner_executable_dir();
  if (exe_dir.empty()) {
    return;
  }
  const std::string base = exe_dir + "/data/flutter_assets/assets/icons/";
  const std::string primary = base + "icon.png";
  const std::string fallback = base + "32x32.png";
  const std::string icon_path =
      linux_runner_file_exists(primary)
          ? primary
          : (linux_runner_file_exists(fallback) ? fallback : "");
  if (icon_path.empty()) {
    return;
  }
  g_autoptr(GError) error = nullptr;
  if (!gtk_window_set_icon_from_file(window, icon_path.c_str(), &error)) {
    g_warning("Could not load window icon '%s': %s", icon_path.c_str(),
              error != nullptr ? error->message : "unknown error");
  }
}

DesktopWindowChannel* desktop_window_channel_new(GApplication* app,
                                                 GtkWindow* window,
                                                 FlView* view) {
  auto* self = new DesktopWindowChannel();
  self->app = app;
  self->window = window;

  FlEngine* engine = fl_view_get_engine(view);
  FlBinaryMessenger* messenger = fl_engine_get_binary_messenger(engine);
  g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
  self->channel = fl_method_channel_new(messenger, kDesktopWindowChannelName,
                                        FL_METHOD_CODEC(codec));
  self->tray = linux_tray_icon_new(self->channel);
  fl_method_channel_set_method_call_handler(self->channel, OnMethodCall, self,
                                            nullptr);

  self->press_gesture = gtk_gesture_multi_press_new(GTK_WIDGET(window));
  gtk_event_controller_set_propagation_phase(
      GTK_EVENT_CONTROLLER(self->press_gesture), GTK_PHASE_CAPTURE);
  gtk_gesture_single_set_button(GTK_GESTURE_SINGLE(self->press_gesture), 1);
  self->press_signal_id = g_signal_connect(
      self->press_gesture, "pressed", G_CALLBACK(OnGesturePressed), self);

  self->delete_event_id = g_signal_connect(
      window, "delete-event", G_CALLBACK(OnWindowDeleteEvent), self);
  self->window_state_event_id = g_signal_connect(
      window, "window-state-event", G_CALLBACK(OnWindowStateEvent), self);
  self->window_destroy_id =
      g_signal_connect(window, "destroy", G_CALLBACK(OnWindowDestroy), self);

  return self;
}

void desktop_window_channel_free(DesktopWindowChannel* self) {
  if (self == nullptr) {
    return;
  }
  g_clear_pointer(&self->tray, linux_tray_icon_free);
  if (self->channel != nullptr) {
    fl_method_channel_set_method_call_handler(self->channel, nullptr, nullptr,
                                              nullptr);
    g_clear_object(&self->channel);
  }
  if (self->press_gesture != nullptr && self->press_signal_id != 0) {
    g_signal_handler_disconnect(self->press_gesture, self->press_signal_id);
    self->press_signal_id = 0;
  }
  g_clear_object(&self->press_gesture);
  if (self->window != nullptr) {
    if (self->delete_event_id != 0) {
      g_signal_handler_disconnect(self->window, self->delete_event_id);
      self->delete_event_id = 0;
    }
    if (self->window_state_event_id != 0) {
      g_signal_handler_disconnect(self->window, self->window_state_event_id);
      self->window_state_event_id = 0;
    }
    if (self->window_destroy_id != 0) {
      g_signal_handler_disconnect(self->window, self->window_destroy_id);
      self->window_destroy_id = 0;
    }
    self->window = nullptr;
  }
  delete self;
}
