namespace Fenxiang.App.UI;

/// <summary>Owns only the interactive desktop icon. Exiting the UI does not stop the service.</summary>
internal sealed class TrayController : IDisposable
{
    private readonly Form _owner;
    private readonly ContextMenuStrip _menu;
    private readonly ToolStripMenuItem _status;
    private readonly ToolStripMenuItem _service;
    private readonly ToolStripMenuItem _send;
    private bool? _running;
    private bool _exiting;
    private bool _disposed;

    internal NotifyIcon Icon { get; }

    internal TrayController(Form owner, Action send, Action openFolder,
        Action<bool> changeService, Action disableTray)
    {
        _owner = owner;
        _menu = new ContextMenuStrip { ShowImageMargin = false, ShowCheckMargin = false };
        _status = Add("status", "Fenxiang", null);
        _status.Enabled = false;
        _menu.Items.Add(new ToolStripSeparator());
        Add("show", "打开设置", Restore);
        _send = Add("send", "选文件并发送…", send);
        Add("folder", "打开接收文件夹", openFolder);
        _menu.Items.Add(new ToolStripSeparator());
        _service = Add("service", "启动后台服务", () =>
        {
            if (_running is bool running) changeService(!running);
        });
        Add("disable", "关闭托盘并显示设置", () =>
        {
            Restore();
            disableTray();
        });
        _menu.Items.Add(new ToolStripSeparator());
        Add("exit", "退出托盘（保留服务状态）", Exit);

        Icon = new NotifyIcon
        {
            Icon = owner.Icon ?? SystemIcons.Application,
            ContextMenuStrip = _menu
        };
        Icon.MouseClick += OnMouseClick;
        Icon.MouseDoubleClick += OnMouseClick;
        _owner.FormClosing += OnClosing;
        _owner.Resize += OnResize;
        _owner.Disposed += OwnerDisposed;
        Update("正在查询服务", null, false);
    }

    private ToolStripMenuItem Add(string name, string text, Action? action)
    {
        var item = new ToolStripMenuItem(text) { Name = name, Padding = new Padding(12, 5, 12, 5) };
        if (action is not null)
            item.Click += (_, _) => { if (!_disposed && !_exiting) action(); };
        _menu.Items.Add(item);
        return item;
    }

    internal bool Enabled
    {
        get => !_disposed && Icon.Visible;
        set
        {
            if (_disposed || value == Icon.Visible) return;
            if (!value && !_exiting && (!_owner.Visible || _owner.WindowState == FormWindowState.Minimized))
                Restore();
            Icon.Visible = value;
        }
    }

    internal void Update(string status, bool? running, bool canSend)
    {
        if (_disposed) return;
        _running = running;
        var caption = "Fenxiang · " + status;
        if (_status.Text != caption)
        {
            _status.Text = caption;
            Icon.Text = caption.Length <= 63 ? caption : caption[..62] + "…";
        }
        _send.Enabled = running == true && canSend;
        _service.Text = running switch
        {
            true => "停止后台服务",
            false => "启动后台服务",
            null => "后台服务暂不可操作"
        };
        _service.Enabled = running.HasValue;
    }

    private void OnMouseClick(object? sender, MouseEventArgs e)
    {
        if (e.Button == MouseButtons.Left) Restore();
    }

    internal void Restore()
    {
        if (_disposed || _exiting || _owner.IsDisposed) return;
        if (_owner.WindowState == FormWindowState.Minimized)
            _owner.WindowState = FormWindowState.Normal;
        if (!_owner.Visible) _owner.Show();
        _owner.Activate();
    }

    private void OnResize(object? sender, EventArgs e)
    {
        if (Enabled && !_exiting && _owner.WindowState == FormWindowState.Minimized)
            _owner.Hide();
    }

    private void OnClosing(object? sender, FormClosingEventArgs e)
    {
        if (!Enabled || _exiting || e.CloseReason != CloseReason.UserClosing) return;
        e.Cancel = true;
        _owner.Hide();
    }

    // Also used by installer migration and self-update, which must release the running EXE.
    internal void Exit()
    {
        if (_disposed || _exiting) return;
        _exiting = true;
        _owner.Close();
    }

    private void OwnerDisposed(object? sender, EventArgs e) => Dispose();

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _owner.FormClosing -= OnClosing;
        _owner.Resize -= OnResize;
        _owner.Disposed -= OwnerDisposed;
        Icon.Visible = false;
        Icon.MouseClick -= OnMouseClick;
        Icon.MouseDoubleClick -= OnMouseClick;
        Icon.ContextMenuStrip = null;
        Icon.Dispose();
        _menu.Dispose();
    }
}
