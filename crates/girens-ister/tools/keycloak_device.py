#!/usr/bin/env python3
"""Approve a sign-in with a code, as someone with a phone would.

    keycloak_device.py <code> [user] [password] [page]

A television shows a code to type at the provider on another device. This
types it at the Keycloak of Ister's development stack (user and password
"ister"), signs in and grants the device what it asks.
"""
import sys, re, html, urllib.request, urllib.parse, urllib.error
code = sys.argv[1]; user = sys.argv[2] if len(sys.argv) > 2 else "ister"; password = sys.argv[3] if len(sys.argv) > 3 else "ister"
page = sys.argv[4] if len(sys.argv) > 4 else "http://localhost:8060/realms/Ister/device"
class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k): return None
opener = urllib.request.build_opener(NoRedirect())
# Keycloak marks its cookies Secure, which a cookie jar would hold back over http.
cookies = {}
def ask(url, data=None):
    """The page at `url`, after every redirect."""
    for _ in range(10):
        headers = {"Cookie": "; ".join(f"{k}={v}" for k, v in cookies.items())}
        body = urllib.parse.urlencode(data).encode() if data else None
        try:
            answer = opener.open(urllib.request.Request(url, body, headers))
        except urllib.error.HTTPError as err:
            answer = err
        for cookie in answer.headers.get_all("Set-Cookie") or []:
            name, _, value = cookie.split(";")[0].partition("=")
            cookies[name] = value
        to = answer.headers.get("Location")
        if answer.status not in (301, 302, 303) or not to:
            return answer.read().decode()
        url, data = urllib.parse.urljoin(url, to), None
    sys.exit("sent around in circles")
def form(text):
    return urllib.parse.urljoin(page, html.unescape(re.search(r'<form[^>]*action="([^"]+)"', text).group(1)))
text = ask(f"{page}?user_code={urllib.parse.quote(code)}")
if 'name="password"' not in text: sys.exit("no form to sign in at: is the code right?")
text = ask(form(text), {"username": user, "password": password, "credentialId": ""})
# Asked whether the device may have what it wants.
if 'name="accept"' in text: text = ask(form(text), {"accept": "Yes"})
title = re.search(r"<title>([^<]*)</title>", text)
print("Device Login Successful" in text and "approved" or f"not approved: {title and title.group(1)}")
