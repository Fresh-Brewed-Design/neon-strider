# Your own Firebase project for DATA_HAVEN

DATA_HAVEN syncs Neon Strider between your devices through Firebase. The official build's
built-in project only accepts Fresh Brewed Design's own account, so anyone else brings a project
of their own. It takes about 10 minutes in the Firebase console, needs a Google account and
costs nothing: no card, no paid plan.

You need Neon Strider with DATA_HAVEN switched on (System -> Labs -> DATA_HAVEN).

## 1. Create a project

1. Open the Firebase console at `console.firebase.google.com` and sign in with your Google
   account.
2. Click **Create a project** (or **Add project**).
3. Name it, for example `my-walks`. Firebase adds a few characters to make the project ID
   unique, such as `my-walks-1a2b3`.
4. Google Analytics is not needed: switch it off, then click **Create project**.

## 2. Turn on Email/Password and add an account

1. In the left menu, open **Build -> Authentication** and click **Get started**.
2. On the **Sign-in method** tab, click **Email/Password**, switch on the first switch
   (**Email/Password**, not the passwordless link), and click **Save**.
3. On the **Users** tab, click **Add user**, type the email address and the password you will
   sign in to Neon Strider with, and click **Add user**. The address doesn't need to be real
   mail; nothing is sent to it.

## 3. Create the Firestore database

1. Open **Build -> Firestore Database** and click **Create database**.
2. Keep the database ID `(default)`.
3. Pick a location near you. It can't be changed later.
4. Choose **Start in production mode** and click **Create**. Production mode refuses every read
   and write until the next step puts Neon Strider's rules in place.

## 4. Paste Neon Strider's rules

1. In **Firestore Database**, open the **Rules** tab.
2. Replace everything in the editor with the contents of
   [`cloud/firestore.rules`](../cloud/firestore.rules) from this repository.
3. Click **Publish**.

With the Firebase CLI instead, from a copy of the repository:

```
firebase login
firebase deploy --only firestore:rules --config cloud/firebase.json --project <your project ID>
```

The rules let each signed-in account read and write only its own data, and check the shape of
everything Neon Strider stores.

Paste them again when a release says the rules changed: an older copy refuses the new fields,
and the settings stop syncing until it is replaced. The body mass (#578) is one such change.

## 5. Copy the web config into Neon Strider

1. Click the gear beside **Project Overview** and open **Project settings**, **General** tab.
2. Under **Your apps**, click the web icon (`</>`). Give the app a nickname such as
   `Neon Strider`, leave Firebase Hosting off, and click **Register app**.
3. The console shows a `firebaseConfig` snippet. Copy it whole, from `const firebaseConfig = {`
   to `};`. You can come back to it later under **Your apps**.
4. In Neon Strider, open **System -> LINKS -> DATA_HAVEN**, click **USE YOUR OWN PROJECT**,
   paste the snippet into **Web config** (or **PICK FILE** for a saved copy) and click
   **SAVE PROJECT**.
5. Click **TEST**. Each check says in one sentence what it found: the project answers,
   Email/Password sign-in is on, the database exists, and the rules are Neon Strider's (someone
   else's data is refused). Fix anything it flags, then test again.
6. Sign in with the email and password from step 2. Click **TEST** again: signed in, it also
   checks that your own data is readable.

The values in the web config (project ID, API key, app ID) are public identifiers, not
secrets: every web app built on a project carries them. Your data is protected by the rules and
by your account's password. Neon Strider keeps the config as a setting, never stores your
password, and keeps only Firebase's sign-in token, in Windows Credential Manager or the macOS
Keychain.

On the phone, **SHOW QR** shows the config as a QR code to scan. It holds the config only,
never a password or a token.

**USE BUILT-IN** switches back to the built-in project. Switching projects signs DATA_HAVEN
out; your walks stay on the PC either way.

## The free plan's limits

Firebase's free plan (Spark) needs no card and has daily limits for the whole project:

- 50,000 document reads, 20,000 writes and 20,000 deletes a day;
- 1 GiB of stored data.

Neon Strider stays far inside them. An hour's walk is 7 writes. Each device reads about 1,500
documents a day to stay in sync, and never more than half the daily reads, so a phone and two
PCs fit together. A year of three half-hour walks a day, with a reading for every second, is
about 100 MB, a tenth of the free storage.

If a day's limit is ever reached, Firebase refuses further reads or writes until midnight
Pacific time. Nothing is lost: Neon Strider keeps everything on the PC and sends it the next
day.

## Optional: lock the API key to Firebase

In the Google Cloud console (`console.cloud.google.com`, same project), open
**APIs & Services -> Credentials**, click the key named **Browser key (auto created by
Firebase)**, and under **API restrictions** pick **Restrict key** with only **Identity Toolkit
API**, **Token Service API** and **Cloud Firestore API**. Leave **Application restrictions** at
**None**: a desktop app sends no website address. Run **TEST** again afterwards.

## Optional: Google sign-in on your own project

Neon Strider signs in to your own project with email and password, which needs no OAuth client
and no signing fingerprints. Google sign-in needs a build of your own: create a **Desktop app**
OAuth client in the Google Cloud console (**APIs & Services -> Credentials -> Create
credentials -> OAuth client ID**), turn on **Google** under Authentication's **Sign-in
method**, and build Neon Strider with your project's values in `.env.local` (names in
`.env.example`, see docs/cloud.md).
