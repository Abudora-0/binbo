# Create your Google OAuth client

Binbo signs in with a Google app that you own. This takes about 10 minutes and is free.
One client works for all your Google accounts. Google renames console menus now and then,
so a label may differ slightly from what is written here.

## 1. Project and API
1. Open https://console.cloud.google.com/ and sign in with any Google account you own.
2. Open the project picker at the top, choose **New project**, name it `Binbo`, and select it.
3. Go to **APIs & Services > Library**, search for **Google Drive API**, and click **Enable**.

## 2. Consent screen
1. Open **Google Auth Platform** (also reachable as **APIs & Services > OAuth consent screen**) and click **Get started**.
2. App name `Binbo`, support email: yours.
3. Audience: **External**.
4. Add your contact email, accept the policy, and click **Create**.
5. Under **Data Access**, click **Add or remove scopes**, paste `https://www.googleapis.com/auth/drive`
   into the manual box, add it, and **Save**.

## 3. Publish
Under **Audience**, click **Publish app** and confirm. The status must read **In production**.
If it stays on **Testing**, every sign-in expires after 7 days.

If the button is greyed out, fill in **Branding** first:

| Field | Value |
|---|---|
| App name | `Binbo` |
| User support email | yours |
| App logo | leave empty, uploading one requires verification |
| Application home page | `https://binbo-drive.vercel.app/` |
| Application privacy policy link | `https://binbo-drive.vercel.app/privacy.html` |
| Terms of service link | leave empty |
| Authorized domains | `binbo-drive.vercel.app` |
| Developer contact information | yours |

Both pages come from [site/](../site) and are hosted in the Vercel project `binbo-drive`.
You do not need to submit the app for verification for personal use.

To try Binbo before publishing, stay on **Testing** and add your Google accounts under
**Audience > Test users**. Those sign-ins expire after 7 days.

## 4. Client
1. Under **Clients**, click **Create client**.
2. Application type: **Desktop app**. Name it `Binbo desktop`.
3. Copy the **Client ID** and **Client secret** right away. Newer consoles show the secret only once.

## 5. In Binbo
1. Paste both into **Google connection** and click **Save**. The secret is stored in Windows Credential Manager.
2. Type a name such as `Personal` and click **Sign in with Google**.
3. In the browser, pick the account. On **Google hasn't verified this app**, click **Advanced**,
   then **Go to Binbo (unsafe)**. The warning appears because the app is yours and unverified.
4. Tick the Drive permission if asked, and continue.
5. Repeat with a second name for your second account.

Test with a spare Google account first. Never paste the client secret into a chat or commit it.
