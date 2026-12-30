// Runs inside KWin and reports the windows to the agent whenever they change.
// SERVICE is replaced by the bus name of the agent.
const recent = [];
let waiting = false;

function report() {
    waiting = false;
    const place = (w) => {
        const i = recent.indexOf(String(w.internalId));
        return i < 0 ? recent.length + 1000 - w.stackingOrder : i;
    };
    const windows = workspace.windowList()
        .filter((w) => (w.normalWindow || w.dialog) && !w.skipTaskbar)
        .sort((a, b) => place(a) - place(b))
        .map((w) => ({
            id: String(w.internalId),
            title: w.caption,
            app: w.desktopFileName,
            window_class: w.resourceClass,
            active: w.active,
            minimized: w.minimized,
            maximized: w.maximizeMode === 3,
            fullscreen: w.fullScreen,
            desktops: w.desktops.map((d) => d.id),
        }));
    const desktops = workspace.desktops.map((d) => ({
        id: d.id, name: d.name, active: d === workspace.currentDesktop,
    }));
    const monitors = workspace.screens.map((s) => ({
        id: s.name,
        name: [s.manufacturer, s.model].filter((t) => t).join(" ") || s.name,
        x: Math.round(s.geometry.x), y: Math.round(s.geometry.y),
        width: Math.round(s.geometry.width), height: Math.round(s.geometry.height),
    }));
    // A dialog belongs to the program of its window, whatever it calls itself.
    let top = workspace.activeWindow;
    while (top && top.transientFor) top = top.transientFor;
    const front = top ? { app: top.desktopFileName, window_class: top.resourceClass } : null;
    callDBus("SERVICE", "/windows", "io.github.remoteanything.Windows", "Report",
        JSON.stringify({ windows, desktops, monitors, front }));
}

const timer = new QTimer();
timer.singleShot = true;
timer.interval = 30;
timer.timeout.connect(report);

// Many things change at once, for example when a window opens.
function changed() {
    if (!waiting) {
        waiting = true;
        timer.start();
    }
}

function follow(w) {
    [w.captionChanged, w.minimizedChanged, w.maximizedChanged, w.fullScreenChanged, w.desktopsChanged,
        w.desktopFileNameChanged, w.skipTaskbarChanged, w.windowClassChanged]
        .forEach((signal) => { if (signal) signal.connect(changed); });
}

workspace.windowActivated.connect((w) => {
    if (w) {
        const id = String(w.internalId);
        const i = recent.indexOf(id);
        if (i >= 0) recent.splice(i, 1);
        recent.unshift(id);
        recent.length = Math.min(recent.length, 200);
    }
    changed();
});
workspace.windowAdded.connect((w) => { follow(w); changed(); });
workspace.windowRemoved.connect(changed);
workspace.currentDesktopChanged.connect(changed);
workspace.desktopsChanged.connect(changed);
workspace.screensChanged.connect(changed);
workspace.virtualScreenGeometryChanged.connect(changed);
workspace.windowList().forEach(follow);
report();
