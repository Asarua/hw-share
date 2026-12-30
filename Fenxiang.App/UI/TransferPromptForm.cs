using System.Diagnostics;
using System.Drawing.Drawing2D;
using Fenxiang.Core.Ipc;

namespace Fenxiang.App.UI;

/// <summary>Per-transfer dialog. A missing, cancelled or expired decision always means no.</summary>
internal sealed class TransferPromptForm : Form
{
    private static readonly Color Ink = Color.FromArgb(27, 39, 57);
    private static readonly Color Muted = Color.FromArgb(82, 99, 121);
    private static readonly Color Accent = Color.FromArgb(0, 92, 171);
    private static readonly Color Tint = Color.FromArgb(236, 245, 255);
    private static readonly Color Rule = Color.FromArgb(220, 228, 237);

    private readonly TransferPrompt _prompt;
    private readonly Func<CancellationToken, Task<TransferPrompt>> _refresh;
    private readonly CancellationTokenSource _lifetime;
    private readonly Stopwatch _elapsed = Stopwatch.StartNew();
    private readonly System.Windows.Forms.Timer _timer = new() { Interval = 200 };
    private readonly Font _heading = new("Microsoft YaHei UI", 15F, FontStyle.Bold);
    private readonly Font _strong = new("Microsoft YaHei UI", 10F, FontStyle.Bold);
    private readonly Font _body = new("Microsoft YaHei UI", 9.5F);
    private readonly Font _caption = new("Microsoft YaHei UI", 9F);
    private readonly Label _remaining;
    private readonly Button _confirm;
    private readonly Button _cancel;
    private bool _closing;

    public string? Choice { get; private set; }

    public TransferPromptForm(TransferPrompt prompt,
        Func<CancellationToken, Task<TransferPrompt>> refresh, CancellationToken ct)
    {
        _prompt = prompt;
        _refresh = refresh;
        _lifetime = CancellationTokenSource.CreateLinkedTokenSource(ct);
        SuspendLayout();
        Font = _body;
        AutoScaleDimensions = new SizeF(96, 96);
        AutoScaleMode = AutoScaleMode.Dpi;
        FormBorderStyle = FormBorderStyle.FixedDialog;
        StartPosition = FormStartPosition.CenterScreen;
        MaximizeBox = MinimizeBox = false;
        BackColor = Color.White;
        ForeColor = Ink;
        Text = prompt.Incoming ? "Fenxiang · 接收文件" : "Fenxiang · 发送文件";
        using var icon = typeof(TransferPromptForm).Assembly.GetManifestResourceStream("Fenxiang.App.Assets.app.ico");
        if (icon is not null)
            Icon = new Icon(icon);

        int footer = prompt.Incoming ? 272 : 433;
        ClientSize = new Size(526, footer + 76);
        AddText(prompt.Incoming ? "是否接收文件？" : "选择接收设备", 24, 16, 306, 36, _heading, Ink);
        _remaining = AddText("", 334, 16, 168, 36, _caption, Muted);
        _remaining.TextAlign = ContentAlignment.MiddleRight;

        string summary = $"{prompt.FileCount} 个文件";
        if (prompt.TotalBytes >= 0)
            summary += "   ·   " + FormatSize(prompt.TotalBytes);
        string first = Clean(prompt.FirstFile);
        if (first.Length == 0)
            first = prompt.Incoming ? "对方尚未提供文件名" : "已选文件";
        else if (prompt.FileCount > 1)
            first = "首个文件   " + first;

        Controls.Add(new Panel { Bounds = new Rectangle(0, footer, 526, 1), BackColor = Rule });
        _cancel = AddButton(prompt.Incoming ? "拒绝" : "取消", 298, footer + 18, 92, 2);
        _cancel.Click += (_, _) => Close();
        CancelButton = _cancel;
        _confirm = AddButton(prompt.Incoming ? "接收" : "发送", 402, footer + 18, 100, 3);
        _confirm.BackColor = Accent;
        _confirm.ForeColor = Color.White;
        _confirm.FlatAppearance.BorderSize = 0;
        _confirm.FlatAppearance.MouseOverBackColor = Color.FromArgb(0, 76, 146);
        _confirm.EnabledChanged += (_, _) => _confirm.BackColor =
            _confirm.Enabled ? Accent : Color.FromArgb(226, 232, 240);
        _confirm.Enabled = prompt.Incoming;

        if (prompt.Incoming)
        {
            AddText("来自", 24, 64, 56, 28, _body, Muted);
            AddText(Clean(prompt.Peer, "未知设备"), 84, 64, 418, 28, _strong, Ink);
            AddText(Clean(prompt.Detail), 84, 92, 418, 24, _caption, Muted);
            AddText(summary, 24, 136, 478, 28, _strong, Ink);
            AddText(first, 24, 164, 478, 28, _body, Muted);
            AddText(Clean(prompt.Hint, "请核对发送设备。只接收你正在等待的文件。"), 24, 212, 478, 40, _body, Accent);
            _confirm.Click += (_, _) => Decide(TransferPrompt.Accept);
        }
        else
        {
            AddText(summary, 24, 55, 478, 26, _strong, Ink);
            AddText(first, 24, 82, 478, 26, _body, Muted);
            AddPicker(footer);
        }

        _timer.Tick += (_, _) => CheckDeadline();
        ResumeLayout(true);
        ActiveControl = _cancel;
    }

    private void AddPicker(int footer)
    {
        var status = AddText("正在搜索附近的设备…", 24, 342, 478, 43, _caption, Muted);
        AddText("只发送到选中的设备。连接失败时会停止发送。", 24, 388, 478, 26, _caption, Accent);
        var frame = new Panel { Bounds = new Rectangle(24, 125, 478, 212), BackColor = Rule, Padding = new Padding(1) };
        var list = new ListBox
        {
            Name = "Devices", AccessibleName = "接收设备", TabIndex = 0, Dock = DockStyle.Fill,
            BorderStyle = BorderStyle.None, IntegralHeight = false, DrawMode = DrawMode.OwnerDrawFixed,
            ItemHeight = 52, SelectionMode = SelectionMode.One, Enabled = false, Visible = false
        };
        list.HandleCreated += (_, _) => list.ItemHeight = list.LogicalToDeviceUnits(52);
        list.DpiChangedAfterParent += (_, _) => list.ItemHeight = list.LogicalToDeviceUnits(52);
        list.DrawItem += (_, e) => DrawDevice(list, e);
        var empty = new Label
        {
            Dock = DockStyle.Fill, TextAlign = ContentAlignment.MiddleCenter, UseMnemonic = false,
            ForeColor = Muted, BackColor = Color.FromArgb(248, 250, 253), Text = "正在搜索…"
        };
        frame.Controls.Add(list);
        frame.Controls.Add(empty);
        empty.BringToFront();
        Controls.Add(frame);

        var rescan = AddButton("重新搜索", 24, footer + 18, 112, 1);
        list.SelectedIndexChanged += (_, _) => _confirm.Enabled = list.Enabled && list.SelectedItem is Row;
        _confirm.Click += (_, _) =>
        {
            if (list.Enabled && list.SelectedItem is Row row)
                Decide(row.Device.Id);
        };

        async Task ScanAsync()
        {
            if (_closing || !rescan.Enabled)
                return;

            _confirm.Enabled = list.Enabled = rescan.Enabled = false;
            list.Visible = false;
            list.Items.Clear();
            empty.Text = "正在搜索…";
            empty.Visible = true;
            status.Text = "请在接收设备上开启分享功能，并保持屏幕亮起。";
            try
            {
                var response = await _refresh(_lifetime.Token);
                if (_closing || _lifetime.IsCancellationRequested)
                    return;

                foreach (var device in response.Devices)
                    list.Items.Add(new Row(device));
                list.ClearSelected();
                var count = list.Items.Count;
                list.Visible = list.Enabled = count > 0;
                empty.Text = "没有找到可接收的设备";
                empty.Visible = count == 0;
                status.Text = Clean(response.Hint, count == 0
                    ? "请确认对方已开启分享功能，然后重新搜索。"
                    : $"找到 {count} 台设备，请核对名称和连接信息。");
            }
            catch (Exception) when (_closing || _lifetime.IsCancellationRequested) { }
            catch (Exception)
            {
                empty.Text = "搜索失败";
                status.Text = "请检查网络、蓝牙和后台服务，然后重新搜索。";
            }
            finally
            {
                if (!_closing)
                    rescan.Enabled = true;
            }
        }

        Shown += async (_, _) => await ScanAsync();
        rescan.Click += async (_, _) => await ScanAsync();
    }

    private sealed record Row(TransferDevice Device)
    {
        public string Name { get; } = Clean(Device.Name, "未知设备");
        public string Channel { get; } = Clean(Device.Channel);
        public string Detail { get; } = Clean(Device.Detail);
        public override string ToString() => $"{Name}   {Channel}   {Detail}";
    }

    private void DrawDevice(ListBox list, DrawItemEventArgs e)
    {
        if (e.Index < 0 || e.Index >= list.Items.Count || list.Items[e.Index] is not Row row)
            return;
        int Px(int units) => list.LogicalToDeviceUnits(units);
        bool selected = e.State.HasFlag(DrawItemState.Selected);
        var bounds = e.Bounds;
        var g = e.Graphics;
        using var fill = new SolidBrush(selected ? Tint : Color.White);
        g.FillRectangle(fill, bounds);
        using var line = new Pen(Rule);
        g.DrawLine(line, bounds.Left, bounds.Bottom - 1, bounds.Right, bounds.Bottom - 1);
        var smoothing = g.SmoothingMode;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        using var ring = new Pen(selected ? Accent : Muted, Px(2));
        g.DrawEllipse(ring, Px(15), bounds.Top + Px(19), Px(14), Px(14));
        if (selected)
        {
            using var dot = new SolidBrush(Accent);
            g.FillEllipse(dot, Px(18), bounds.Top + Px(22), Px(8), Px(8));
        }
        g.SmoothingMode = smoothing;

        const TextFormatFlags flags = TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix |
            TextFormatFlags.SingleLine | TextFormatFlags.VerticalCenter;
        TextRenderer.DrawText(g, row.Name, _strong, new Rectangle(Px(41), bounds.Top + Px(3),
            bounds.Width - Px(180), Px(25)), selected ? Accent : Ink, flags);
        TextRenderer.DrawText(g, row.Channel, _caption, new Rectangle(bounds.Right - Px(134), bounds.Top + Px(3),
            Px(120), Px(25)), Accent, flags | TextFormatFlags.Right);
        TextRenderer.DrawText(g, row.Detail, _caption, new Rectangle(Px(41), bounds.Top + Px(26),
            bounds.Width - Px(55), Px(22)), Muted, flags);
        e.DrawFocusRectangle();
    }

    private void Decide(string id)
    {
        if (_closing || !CheckDeadline() || string.IsNullOrWhiteSpace(id))
            return;
        Choice = id;
        Close();
    }

    protected override void OnShown(EventArgs e)
    {
        if (!CheckDeadline())
            return;
        _timer.Start();
        base.OnShown(e);
    }

    private bool CheckDeadline()
    {
        if (_closing)
            return false;
        int seconds = _prompt.TimeoutSeconds - (int)_elapsed.Elapsed.TotalSeconds;
        if (_lifetime.IsCancellationRequested || seconds <= 0)
        {
            Close();
            return false;
        }
        _remaining.Text = _prompt.Incoming ? $"{seconds} 秒后自动拒绝" : $"{seconds} 秒后取消";
        return true;
    }

    protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
    {
        // Enter from another active application must never approve an incoming transfer.
        if (_prompt.Incoming && (keyData & Keys.KeyCode) == Keys.Enter)
            return true;
        return base.ProcessCmdKey(ref msg, keyData);
    }

    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        _closing = true;
        _timer.Stop();
        _lifetime.Cancel();
        base.OnFormClosing(e);
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            _closing = true;
            _timer.Dispose();
            _lifetime.Dispose();
            _heading.Dispose();
            _strong.Dispose();
            _body.Dispose();
            _caption.Dispose();
        }
        base.Dispose(disposing);
    }

    private Label AddText(string text, int x, int y, int width, int height, Font font, Color color)
    {
        var label = new Label
        {
            Text = text, Bounds = new Rectangle(x, y, width, height), Font = font, ForeColor = color,
            UseMnemonic = false, AutoEllipsis = true, TextAlign = ContentAlignment.MiddleLeft
        };
        Controls.Add(label);
        return label;
    }

    private Button AddButton(string text, int x, int y, int width, int index)
    {
        var button = new Button
        {
            Text = text, Bounds = new Rectangle(x, y, width, 38), FlatStyle = FlatStyle.Flat,
            UseMnemonic = false, BackColor = Color.White, TabIndex = index, Cursor = Cursors.Hand
        };
        button.FlatAppearance.BorderColor = Rule;
        button.FlatAppearance.MouseOverBackColor = Tint;
        Controls.Add(button);
        return button;
    }

    private static string Clean(string? value, string fallback = "")
    {
        // Peer-provided names must not create extra lines or change text direction.
        var text = TransferPrompt.Display(value, 180);
        return text.Length == 0 ? fallback : text;
    }

    private static string FormatSize(long bytes) => bytes switch
    {
        < 1024 => $"{bytes} B",
        < 1024 * 1024 => $"{bytes / 1024d:0.#} KB",
        < 1024 * 1024 * 1024 => $"{bytes / (1024d * 1024):0.#} MB",
        _ => $"{bytes / (1024d * 1024 * 1024):0.##} GB"
    };
}
