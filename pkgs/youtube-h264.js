// Tell pages that VP8, VP9 and AV1 cannot be played, so YouTube streams
// H.264 (at most 1080p) instead. A CPU decodes H.264 several times cheaper
// than VP9 or AV1, which matters where the browser has no hardware decoder
// (Raspberry Pi). Like h264ify, and for the Media Capabilities API too.
(() => {
    const blocked = /\b(vp0?[89]|av01|av1)\b/i;
    const refused = (type) => typeof type === "string" && blocked.test(type);

    const wrap = (owner, name, answer) => {
        const original = owner?.[name];
        if (typeof original !== "function") {
            return;
        }
        Object.defineProperty(owner, name, {
            configurable: true,
            writable: true,
            value: function (type, ...rest) {
                return refused(type) ? answer(type) : original.call(this, type, ...rest);
            },
        });
    };

    wrap(window.MediaSource, "isTypeSupported", () => false);
    wrap(window.ManagedMediaSource, "isTypeSupported", () => false);
    wrap(window.HTMLMediaElement?.prototype, "canPlayType", () => "");

    const capabilities = window.MediaCapabilities?.prototype;
    const decodingInfo = capabilities?.decodingInfo;
    if (typeof decodingInfo === "function") {
        Object.defineProperty(capabilities, "decodingInfo", {
            configurable: true,
            writable: true,
            value: function (config, ...rest) {
                if (refused(config?.video?.contentType)) {
                    return Promise.resolve({supported: false, smooth: false, powerEfficient: false});
                }
                return decodingInfo.call(this, config, ...rest);
            },
        });
    }
})();
