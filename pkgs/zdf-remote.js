(() => {
    const stage = {width: 1280, height: 720};
    const back = {key: "Backspace", code: "Backspace", keyCode: 8};
    const dash = {page: "/dash.html", script: /src="([^"]*dashjs[^"]*\.js[^"]*)"/};

    const fetchText = (url) => {
        const request = new XMLHttpRequest();
        request.open("GET", url, false);
        request.send();
        return request.status === 200 ? request.responseText : "";
    };

    const borrowDash = () => {
        if (window.dashjs || location.pathname.endsWith(dash.page)) {
            return;
        }
        const found = fetchText(new URL(dash.page, location.href)).match(dash.script);
        if (found) {
            (0, eval)(fetchText(new URL(found[1], location.href)));
        }
    };

    const fit = () => {
        const root = document.documentElement;
        if (!root) {
            return;
        }
        const zoom = Math.min(window.innerWidth / stage.width, window.innerHeight / stage.height);
        root.style.setProperty("zoom", String(zoom), "important");
    };

    const translate = (event) => {
        if (event.key !== "Escape" || !event.isTrusted) {
            return;
        }
        event.preventDefault();
        event.stopImmediatePropagation();
        const replacement = new KeyboardEvent(event.type, {
            key: back.key,
            code: back.code,
            repeat: event.repeat,
            bubbles: true,
            cancelable: true,
            composed: true,
        });
        for (const name of ["keyCode", "which"]) {
            Object.defineProperty(replacement, name, {get: () => back.keyCode});
        }
        event.target.dispatchEvent(replacement);
    };

    try {
        borrowDash();
    } catch (error) {
        console.warn("tv remote: no dash.js", error);
    }
    window.addEventListener("keydown", translate, true);
    window.addEventListener("keyup", translate, true);
    window.addEventListener("resize", fit);
    document.addEventListener("readystatechange", fit);
    fit();
})();
