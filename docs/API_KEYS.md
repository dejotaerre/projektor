# Online setup, one step at a time

[Español](API_KEYS.es.md) · [Português (Brasil)](API_KEYS.pt-BR.md) · [Back to Projektor](../README.md)


![Open Settings → Libraries to enter credentials.](images/api-settings.png)

An API key is a credential that lets Projektor ask a service for information. You create it on that service's website and paste it into Projektor once. **You do not need to write code.** Neither key is required for local playback.

Do not post keys in GitHub issues, chat messages or screenshots. If one is exposed, regenerate it on the provider's site and replace it in Projektor.


Start with **TMDB**, test it, then set up OpenSubtitles separately. They are different services with different keys. Open Projektor's settings using the **gear icon at the top**, then select **Libraries**. Scroll down if Automatic subtitles is not visible.

The screenshot shows two separate **Save key / Test connection** pairs. Use the pair directly below the key you just pasted. A successful test produces a confirmation message. You can close Settings afterward; these keys do not require the General page's Save and apply button.


## 1. TMDB: movie and series information

1. Open [The Movie Database](https://www.themoviedb.org/) and create/sign into your account. This is **TMDB, not IMDb**; an Amazon account is not required by this workflow.
2. Open [your API settings](https://www.themoviedb.org/settings/api). Look for **Create** or the link to request an API key. Page labels can change.
3. Read the usage options and terms. For your own non-commercial library, select the option that accurately describes personal use. Do not select personal use for a commercial deployment; consult TMDB instead.
4. If an application form appears, use truthful information. A suitable application name is **Projektor — personal library**; application URL: `https://github.com/dejotaerre/projektor`; type: **Desktop Application**. Description: “Personal desktop media library using TMDB to identify local movies and series and display metadata and artwork.” Supply contact information directly to TMDB, not to this repository. Do not invent details.
5. Complete the provider's process. The credential page may show both an **API key** and an **API Read Access Token**. Projektor accepts either. Copy one, without surrounding spaces.
6. In Projektor, open **Settings → Libraries → Online metadata**. Paste it in the TMDB credential field, click **Save key**, then **Test connection**. The field may clear after saving; that does not mean the key was lost.
7. Wait for the success message. Use a title's **⋮ → Search or correct identification** action to search, inspect the year and synopsis, and choose the correct result. Newly detected titles can be identified automatically when the match is unambiguous.

TMDB documents free non-commercial API usage with attribution; commercial use has different conditions. Read the current [TMDB FAQ](https://developer.themoviedb.org/docs/faq). This guide does not guarantee pricing, acceptance, privacy beyond the provider's policy, or perpetual availability.

## 2. OpenSubtitles.com: automatic subtitles

1. Open [OpenSubtitles.com](https://www.opensubtitles.com/) and create/sign into your account. **Use .com, not the old .org API.**
2. In your profile, open [**API Consumers**](https://www.opensubtitles.com/en/consumers). Follow the official [Getting Started guide](https://opensubtitles.tawk.help/article/getting-started) if the menu has moved.
3. Create an API consumer for your personal Projektor installation. If asked, use the project URL above and describe downloading matching subtitles for your own local library. Read the current terms and quota information before accepting or buying anything.
4. Copy the generated **API key**. A website password is not an API key. The current Projektor configuration asks for the key, not your website password.
5. Open **Settings → Libraries → Automatic subtitles**, paste the key, click **Save key**, then **Test connection**.
6. Open Projektor once to install its background scanner, then leave **Scan in the background** enabled in Settings → Libraries. The window may be closed while new files are detected. The current downloader looks for **Spanish subtitles with an exact file match**, preserves existing subtitles, and may write a sidecar subtitle file beside the video. The folder must be writable for that download.

A successful connection proves that the credential works for the test request, not that every subtitle can be downloaded. Availability, download quotas and provider account requirements may still apply. Do not buy a subscription solely because this guide mentions the API; check the provider's current requirements first.

## What if something goes wrong?

| Symptom | What to check |
| --- | --- |
| Invalid key | Copy the correct credential again; remove spaces; save before testing |
| Connection failure | Internet connection, provider availability and the reported error |
| Quota / wait message | Respect the provider's limit; retry later instead of repeatedly requesting |
| No movie match | Try original/English title and year, then correct identification manually |
| No subtitle downloaded | Existing subtitle, non-Spanish/exact-match availability, quota and folder write permission |
| UI language differs from movie title | Interface and title language are independent settings |

**Without keys you can still start:** add folders, scan, play videos and select subtitles that are already present. Configuring online services later does not require reinstalling Projektor.
