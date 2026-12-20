// Injected only into the main frame, in Pane's isolated script world.
(() => {
    if (window !== window.top || !window.isSecureContext ||
        !['https:', 'http:'].includes(location.protocol)) return;

    const fields = scope => Array.from(scope.querySelectorAll('input'));
    const visible = el => {
        if (!el || !el.isConnected || el.disabled || el.readOnly ||
            el.closest('[hidden],[inert],[aria-hidden="true"],fieldset:disabled')) return false;
        const box = el.getBoundingClientRect();
        if (box.width < 4 || box.height < 4) return false;
        for (let parent = el; parent; parent = parent.parentElement) {
            const style = getComputedStyle(parent);
            if (style.visibility !== 'visible' || Number(style.opacity) === 0) return false;
        }
        return true;
    };
    const sameSite = form => {
        if (!form) return true;
        try {
            const action = form.getAttribute('action');
            if (action && new URL(action, document.baseURI).origin !== location.origin) return false;
            return Array.from(form.querySelectorAll('[formaction]')).every(
                el => new URL(el.formAction, document.baseURI).origin === location.origin
            );
        } catch { return false; }
    };
    const token = (el, key) => el.autocomplete.toLowerCase().split(/\s+/).includes(key);
    const isLogin = el => el.type === 'password' && visible(el) &&
        !token(el, 'new-password') && !token(el, 'one-time-code') &&
        !/(?:new.?pass|confirm|repeat|otp|verification.?code)/i.test(el.name + ' ' + el.id) &&
        sameSite(el.form);
    const username = pw => {
        const scope = pw.form || pw.closest('[role=form],main,section') || document;
        const candidates = fields(scope).filter(el => el.form === pw.form && visible(el) &&
            ['text', 'email', 'tel'].includes(el.type) && !token(el, 'one-time-code'));
        return candidates.find(el => token(el, 'username')) ||
            candidates.find(el => el.type === 'email' || /user|login|mail|account/i.test(el.name + ' ' + el.id)) ||
            (candidates.length === 1 ? candidates[0] : null);
    };
    let lastPassword = null;
    const send = data => window.webkit.messageHandlers.paneVault.postMessage(
        JSON.stringify({ origin: location.origin, ...data })
    );
    document.addEventListener('focusin', event => {
        if (!event.isTrusted || !(event.target instanceof HTMLInputElement)) return;
        const field = event.target;
        if (isLogin(field)) lastPassword = field;
        else {
            const matches = fields(field.form || document).filter(el => isLogin(el) && username(el) === field);
            lastPassword = matches.length === 1 ? matches[0] : null;
        }
        if (lastPassword) send({ kind: 'offer' });
    }, true);
    document.addEventListener('submit', event => {
        const form = event.target;
        if (!event.isTrusted || !(form instanceof HTMLFormElement) || !sameSite(form)) return;
        const passwords = fields(form).filter(el => el.type === 'password' && visible(el) &&
            !token(el, 'one-time-code') && el.value);
        const pw = passwords.find(el => token(el, 'new-password')) || passwords[0];
        if (!pw || pw.value.length > 8192) return;
        const user = username(pw)?.value.trim();
        if (!user || user.length > 512) return;
        send({ kind: 'save', username: user, password: pw.value });
    }, true);

    const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
    function fill(field, value) {
        setValue.call(field, value);
        for (const type of ['input','change']) field.dispatchEvent(new Event(type, { bubbles: true }));
    }
    window.paneFillLogin = (expected, user, secret) => {
        if (location.origin !== expected || !window.isSecureContext) return false;
        const passwords = fields(document).filter(isLogin);
        const pw = passwords.includes(lastPassword) ? lastPassword :
            (passwords.length === 1 ? passwords[0] : null);
        if (!pw) return false;
        const form = pw.form;
        const account = username(pw);
        if (account) fill(account, user);
        // Reactive forms may have replaced a field in the input listener.
        if (location.origin !== expected || !isLogin(pw) || pw.form !== form) return false;
        fill(pw, secret);
        return true;
    };
})();
