# Using DAKZO

## Before you start

- **Git** and **WebView2** must be installed. Windows 11 already has WebView2.
- **Ollama** provides the AI. Start it and download at least one model that supports tools. DAKZO finds it by itself.
- Running a project's tests in a sandbox also needs WSL 2 with Podman. Everything else works without them.

DAKZO uses AI on your own computer. You can add a cloud AI with a key of your own; see “Connecting real accounts”. A ChatGPT subscription does not include such a key.

## Working with DAKZO

| Mode | What it may do |
| --- | --- |
| Ask | Answer and read project files |
| Plan | Also save a roadmap for you to review |
| Execute | Also propose file edits, commits and pushes. Each one waits for your approval |
| Review | Read changes and comment on them |
| Automatic | Chooses one of these from your message |

- **Projects:** add a folder, then start a chat in it.
- **Continue:** a cancelled, failed or interrupted answer has a Continue button. It goes on from the recorded steps; Regenerate starts again. A task that has used all its steps asks before it takes more.
- **Tested or not:** under "Changed files", every finished task says whether a test passed after its last change. Only recorded test results count, not what the AI writes.
- **Several tasks at once:** Settings, "Tasks that can run at the same time". With Automatic, DAKZO starts another one only while memory, processor and power allow it. Running tasks are not stopped for this.
- **The same task twice:** if another chat of the project is working on the same request, DAKZO asks before starting it again. A scheduled one is skipped and you are told.
- **After a restart:** turn on **Continue interrupted tasks after a restart** in Settings, Startup and background work. A task that a crash or restart cut off then goes on once by itself from its recorded steps. After an emergency stop nothing goes on by itself.
- **After a crash:** turn on **Start DAKZO again after a crash** in the same place. A small separate process then opens DAKZO again if it ends unexpectedly, at most three times in a row. It does nothing after you quit DAKZO or after an emergency stop.
- **One folder, one task:** if two chats want to change the same project folder, the second waits and shows for which chat. **Resume** lets it go on at once. Give tasks their own workspace if they should work side by side.
- **Slow first answer:** the first answer after a pause takes longer, because the AI model is loaded from the disk. DAKZO starts loading it when you begin to type. Each answer shows how long loading, reading and writing took. A smaller model answers faster.
- **Stepping aside:** scheduled tasks and roadmaps pause between steps while the battery or memory is low or a full-screen app is open. Resume makes one go on at once.
- **Roadmaps:** split a larger goal into steps. Each step is its own chat. A failed step is tried once more by itself, knowing what went wrong; a roadmap's options set this from never to three times. Steps you cancelled or refused are not repeated. Only the steps that wait for a failed one stop. With “Done when”, a separate check decides whether a step counts. Pause a roadmap to edit its later steps; earlier versions are kept. A step may add up to three reading steps itself; steps that change files wait for you.
- **Activity:** open any line under an answer to see what really ran, how long it took and its result.
- **Second review:** before a larger commit, another installed model looks at the change, and critical ones such as sign-in or payments should get two reviews. The commit card shows what was found, and says when a review is missing. Reviewers can be wrong; you decide. You can turn this off in Settings.
- **Handing work to another AI:** choose **Hand over to another AI** in a chat's menu. Read the text and copy it into the other AI; DAKZO sends nothing itself. Paste the answer back, and DAKZO compares the commit and files it names with your project before you continue here. Restricted text never goes along, and confidential text only if you switch that on.
- **Learning from your corrections:** when you regenerate an answer in another mode, DAKZO notes it. Once a day, or when you choose **Compare versions now** in Settings, it measures whether a changed rule would have understood more of your requests without breaking its fixed examples. It then suggests the change; nothing happens until you accept, and you can remove it later. The way it searches project files for models without tools is compared in the same way. Approvals and safety rules cannot be learned.
- **Protected rules:** on a project's page, name a file or folder and what must stay true, such as "A discount never makes the total negative". DAKZO then cannot edit it directly. It must work on an isolated copy, all project tests must pass and another local model must find no problem; otherwise the result is withdrawn. If you chose a test for the rule, a small change of the file can also be tried directly on a copy: all tests must pass, another local model must find no problem, and then you are always asked, even if you allowed all edits. Only you can change the rules. The other model can be wrong, so look at the change yourself. For each rule you can choose the test that shows it holds, or let a local model draft one. DAKZO refuses any change that touches that test.
- **Database changes:** in Plan, Execute or Review mode, ask DAKZO to test a migration. It tries the SQL and its way back on a throwaway SQLite database with invented rows, and reports lost data, broken links or an incomplete way back. It cannot connect to a real database; you run the migration yourself. SQL written for another kind of database may fail here without being wrong. If PostgreSQL 12 or newer is installed, a change written for it is tried on a real server that DAKZO starts for a moment and then deletes; your own databases are never contacted.
- **Files in emails and documents:** add files to an email draft, or ask a chat to. You approve exactly these files. A chat can also change words in a Word file or cells in an Excel file; it saves a new file and leaves the original as it was.
- **Private details:** before a text leaves for another AI, DAKZO marks names, addresses, telephone numbers, birth dates and identity numbers. It does not find every one, so read the text. Two lists per project hold words that always go out and words that may stay.
- **Merge conflicts:** in Execute mode, ask DAKZO to solve the conflicts in a file. If both changes can be kept, it shows the result for approval. If they contradict each other, it shows you both and asks. You finish the merge in Git.
- **Pull requests:** after a push to GitHub, the activity shows a button that opens GitHub's page for a new pull request. If you connect GitHub, DAKZO can create the pull request you approved itself. It never merges.
- **Web pages:** off by default. Turn it on in Connected applications. You approve each address. There is no web search.
- **Browser testing:** start your app, then ask in Execute mode, for example: *Test the sign-up form at http://localhost:5173*. You approve the steps. DAKZO uses Edge or Chrome with an empty profile that cannot reach other sites, and saves a screenshot. The steps really run, so they can change your app's own test data.
- **Pictures and scans (Windows):** if your AI model cannot see pictures, the text recognition of Windows reads the words in pictures and scanned PDF files on this computer. Single letters can be wrong, so check important numbers.
- **Dictation (Windows):** select the microphone in the message field. The first time, DAKZO asks for your permission. Windows turns your speech into text on this computer; select the microphone again to stop, or it stops after a minute of silence. Nothing is sent until you send it. Your language needs the speech recognition of Windows; otherwise use Windows key + H.
- **Other programs (Windows):** on the **Security** page switch on **Steps in other desktop programs**, open the program and choose **Allow** next to its name. Then ask, for example: *In Notepad, replace the text with my shopping list*. You see the window, each step and what it would replace before anything happens. DAKZO finds buttons and fields by their names; if two have the same name, it stops instead of guessing. It never reads or fills password and card fields. Terminals, browsers, tools of Windows and password stores can never be allowed, and programs running as administrator cannot be reached. DAKZO cannot undo what another program did.
- **Import chats:** export your data in ChatGPT or Claude and save the file in Downloads. Open History, select **Import chats** and choose what to add. Recognised keys and passwords are hidden. Files inside the export are not imported.
- **Memory:** link a memory to project files, and DAKZO tells you when one of them changes. If two approved memories contradict each other, neither is used until you choose.
- **Daily summary:** on the Dashboard. Settings can also send it as one notification a day.
- **Power and background work:** in **Settings**, choose whether the computer sleeps as usual, stays awake for work while plugged in, or saves the battery by holding background work. No Windows setting is changed. New background work also waits while a full-screen app is open or other programs keep the processor busy; you can turn that off. If a temperature can be read, work pauses when the computer gets too hot. Otherwise chats you start always run.
- **Automatic model choice:** learns from your ratings, failed tasks, edits you undo and how fast each model answers. The activity list shows why a model was chosen.
- **Project check:** open a project and select **Check now**. It looks for leaked secrets, unfinished merges, risky packages, large or copied code, and names that nothing else in the project mentions. It reads files only, so check before removing anything. It can repeat by itself and tells you only about new important problems. Checking online is off until you allow it for that project.
- **App lock:** in Settings, set a passcode of at least 6 characters and write down the recovery code. Lock at any time with Ctrl+L. Work continues while DAKZO is locked, and the emergency stop stays available. The lock protects the window, not the files on this computer. Without the passcode and the recovery code, DAKZO cannot be opened again.
- **Backups:** made daily and kept in DAKZO's data folder. They are encrypted only if you turned encryption on. “Copy to Downloads” can protect a copy with a password; keep that copy on another disk. Without the password nobody can open it. A restore can leave out chats and memories you deleted since.
- **Second place for backups:** in **Settings → Backups**, choose a folder on a USB drive or another disk, and a password. Every backup is then also copied there, sealed with that password. If the disk is away, DAKZO tries again by itself and tells you after three days. To move everything to a new computer, see the next point.
- **Updates:** **Settings → Updates** shows the version you use. If your build has an update key, put a signed update file into Downloads and choose **Update**: DAKZO makes a backup, closes, and opens again as the new version. **Go back** returns to an older version the same way. Files without your signature are refused, and DAKZO never downloads an update by itself. Without an update key, install a newer version with its installer; your data stays.
- **Moving to another computer:** **Settings → Moving to another computer** lists the steps. Take a password-protected backup and save each project as one sealed file with all its commits. On the new computer, put these files into Downloads, restore the backup, then connect each project: choose its folder or open its file. Work that is not committed, files Git ignores and logins are not copied.
- **Storage:** **Settings → Backups** shows what DAKZO, AI models and workspaces take. You can set a limit; DAKZO then tells you when it is passed. It never deletes a model or unfinished work by itself. **Close finished workspaces** removes only folders whose work is committed and merged and that hold no ignored files.
- **Encryption:** off until you turn it on in **Settings → Encryption**. DAKZO shows a recovery code once; write it on paper and type it to confirm. It then makes and checks a backup before it changes anything. Afterwards DAKZO opens as usual under your Windows account, without an extra password. You need the code after reinstalling Windows, on another computer or under another account. If you lose both your Windows account and the code, the chats are gone. Your project folders, copies in Downloads, the separate browser profile with its sign-ins and the data of the Engine room are not encrypted by DAKZO. Someone with special tools may still find traces of files saved before you turned it on; BitLocker for the whole drive prevents that. Anyone who is signed in as you can open DAKZO, so also lock Windows. You can turn encryption off again at any time.
- **Damaged data:** if the saved chat file cannot be read, DAKZO offers to save what is still readable, go back to a backup, or start empty. The damaged file is kept.
- **Summaries:** a chat's menu can write a short summary. History shows and searches it. A chat can also look through earlier chats of the same project. Settings can let a local model summarise longer chats by itself while nothing else runs; this is off at first.
- **Rules and lessons:** a rule can say what it is about, its value, its source, the days it holds and the tests that guard it. DAKZO then reports two rules about the same thing with different values, stops using a rule after its last day, and shows your rules when a change touches their files. A lesson can hold the problem, its cause and what did not help. When DAKZO suggests one after a task, it adds the recorded test results.
- **Memory:** each entry says how far it can be relied on and why, for example because its files are unchanged or it was not confirmed for half a year. Entries that say the same are shown together; only one is sent to the AI.
- **Disk space:** below 1 GB, DAKZO warns you and holds schedules and roadmaps.
- **Find by meaning:** History and chats also find things said in other words when a small embedding model such as `nomic-embed-text` is installed in Ollama. It runs on your computer. Settings has a switch; turning it off deletes what was kept for it.
- **Old chats:** Settings can delete chats you have not used for 30 to 365 days. This is off until you choose it. Pinned chats stay.
- **Old copies:** Settings can also delete earlier versions of saved files, and copies for undo, after 30 to 365 days. This is off until you choose it. The newest version always stays; changes that old can then no longer be undone.
- **AI model in memory:** **Settings → AI and models** shows which model takes memory now, how long it stays after an answer, and lets you free it. When memory runs short and nothing runs, DAKZO lets its models go by itself.
- **Processor and memory limits:** in the same place, choose how much of the processor the AI may use and how much memory stays free for your other programs. Automatic model choice then prefers a model that fits.
- **Work at night:** **Settings → Startup and background work → Work harder at night** lets DAKZO use the whole computer during the hours you set, only while plugged in. It stays quiet, pauses at 80 °C, and tells you in the morning what was done.
- **An exact limit on Windows:** **Most of the processor Ollama may take** holds Ollama at 75, 50 or 25 percent, even on a free computer, so answers take longer. It does not apply at night and ends when DAKZO is closed.
- **Work while DAKZO is closed:** switch on **Do scheduled work while DAKZO is closed** in the same place. After you quit, a small process waits. When a schedule is due or a started roadmap can go on, it opens DAKZO in the tray without a window; after the work DAKZO closes again. After a restart of the computer this works only if DAKZO starts with Windows. After an emergency stop nothing starts.
- **Tray menu:** open DAKZO, cancel running tasks, emergency stop, quit.
- **Administrator rights:** **Security** shows with which rights DAKZO runs. It needs none. One button there lets Windows set up WSL as administrator; Windows asks you itself.
- **Drafted tests:** when DAKZO writes a missing test, it first runs it in the protected area on a copy, once as it is and once with the function switched off. You see whether it passed and whether it would notice a fault. This works for JavaScript and TypeScript with the tests of Node.js, for Python and for Rust; types of TypeScript are not checked. If the project needs packages that the protected area does not have, DAKZO says so instead of blaming the test. Nothing changes before you approve.
- **Comparing models:** where the protected area is ready, each model also writes small functions that fixed tests judge.
- **Document reader:** PDF and Office files are opened in a separate process. If a file makes it fail, it starts again. If it stays off, open **Connected applications** and select **Test it**.
- **Saved solutions:** DAKZO notes what a solution took to find and whether it helped later. It uses one only for a similar question, and no longer when it failed more often than it helped.

## Connecting real accounts

All three are optional and off until you connect them. Enter each key only in DAKZO, never in a chat. It stays on this computer, is protected by your Windows account, and is not part of any backup. **Disconnect** deletes it here; also delete it on the website where you made it.

**GitHub** (free): open a project, then **Pull request → Connect your GitHub account**.

1. On GitHub: Settings → Developer settings → Personal access tokens → Fine-grained tokens → Generate new token.
2. Choose **Only select repositories** and pick the ones DAKZO may use.
3. Give only these rights: Contents read, Actions read, Pull requests read and write.
4. Copy the token into DAKZO.

**Gmail** (free): switch on **Email** under Security, then open **Online services → Connect your Gmail account**.

1. Switch on 2-Step Verification in your Google account.
2. Open myaccount.google.com/apppasswords and create an app password named DAKZO. Google does not offer this for some work accounts and for Advanced Protection.
3. Enter your address and the 16 letters. DAKZO only signs in to check them; it sends nothing.

To see your inbox too, switch on **Read received emails** under Security. DAKZO then shows unread or new emails, sums them up with a model on this computer and drafts answers. It changes nothing in the mailbox, and no cloud AI sees an email.

From then on, an email you approve is really sent. Earlier advance permissions end when you connect or disconnect.

**Cloud AI with Groq** (has a free plan): switch on **Questions for a cloud AI** under Security, then open a project, **Cloud AI → Real cloud AI: Groq**.

1. Create an account at console.groq.com. Add no payment card; then Groq cannot charge you.
2. In Data Controls, switch on **Zero Data Retention**.
3. Create a key and copy it into DAKZO.

Only the text you approve word for word is sent. The free plan has daily limits; when one is reached, the question waits or a local model answers it.

**Claude, ChatGPT, Grok and DeepSeek** (all cost money for each question): in the same place you can connect them with a key you create at platform.claude.com, platform.openai.com, console.x.ai or platform.deepseek.com. Grok (from xAI) and Groq are two different companies. You do not need them; DAKZO works without.

- Pay in only what you are ready to spend, and leave automatic top-up off there.
- Under **What cloud AI may cost**, set a monthly limit; it starts at $5 for all together, and 0 allows no paid question. Before each question you see the most it can cost, and what could go over the limit is not sent.
- Grok 4.7 thinks without a limit, so DAKZO holds back about $3 until its answer is there. Grok 4.3 has a small fixed limit.
- DeepSeek keeps texts in China and may train its models with them. Send nothing there that must stay private.
- The limit counts only questions from DAKZO, with the prices this version knows. The bill of the provider counts.

**Gemini** connects the same way, with a key from aistudio.google.com. Without billing there, Google may use the texts to improve its products. Under **Connected applications** you see all cloud AIs, what each service and project cost this month, and a warning when 80 % of the limit is used.

- **In the chat:** choose a cloud AI in the list of models. You see the exact text and the most it can cost, approve it, and can ask further questions. It cannot open files or run anything on this computer.
- **Suggested for hard questions:** with the automatic model DAKZO says when a cloud AI would do better, why, and what it costs at most. Choose **Answer on this computer** to stay local. Switch this off under **Connected applications**.
- **Pictures:** up to three go along with a question, made smaller and without place or time. Look at them first: DAKZO cannot find private things in a picture.
- **Changes to files:** in **Execute** mode a cloud AI can suggest changes. You choose which files it may see and approve each change, as usual.
- **Handing a chat over:** in the chat's menu choose **Hand over to another AI → Send to a cloud AI**. You approve the text, then compare the answer with your project.
- **When a local answer fails or is poor,** DAKZO offers to ask a cloud AI. Nothing is sent before you approve.
- **Second opinion:** on a waiting change, choose a cloud AI to look at it. You still decide.

**Render, Vercel and Neon**: open **Online services → Your real hosting**, connect with a key and choose what belongs to the project. You see whether it runs and what went online last.

- **Look by itself**: choose 5, 15 or 60 minutes. DAKZO tells you when an address stops answering (two looks in a row, while the provider itself answers), answers again, when a new version is online or failed, and when a setting there changed. This works only while DAKZO runs.
- **Why?** beside a failed version reads the log of the provider and names a cause DAKZO knows, with the lines that show it. **Fix it in a chat** hands them to a chat.
- **Changes after my approval** is off for each application until you switch it on. Then you can prepare publishing a pushed commit, going back to an earlier version and a restart (Render), or a copy and going back in time (Neon). Nothing is sent before you approve that one change under **Waiting for your approval**. DAKZO then looks each minute whether it arrived and answers. If the new version stays silent, DAKZO prepares the way back; you decide.
- Publishing can use up building minutes, and a copy can use up storage of your plan. Changes of a database are not undone by going back to an earlier version of an application.

**GitHub issues as the task list:** connect GitHub with a token that has **Issues read and write**, then choose **Use the issues of …** under **Online services**. DAKZO writes there only the list you approve. In a public repository, findings about weak places are left out.

**Google, Apple or Outlook calendar** (looking only): under **Scheduled tasks**, open **Add a calendar from elsewhere** and paste its private address. For Google this is the **Secret address in iCal format**; it can lag some hours. DAKZO looks again every hour while it runs. Apple only offers a public link: whoever has it can read that calendar.

**Apple calendar, also for changes:** switch on **Calendar** under Security and open **Scheduled tasks → Connect your Apple calendar**.

1. On account.apple.com open **Sign-In and Security → App-Specific Passwords** and create one named DAKZO.
2. Enter the address of your Apple Account and this password, then choose the calendars to show.
3. Add or open an event, press **Show what will be written** and approve it. Repeats and events with guests must be changed in the Apple calendar itself.

**Remarks on a pull request:** with GitHub connected, open the pull request tool of the project and press **Read the remarks**. You can take one into a chat to get a fix suggested, or answer it. An answer appears on GitHub only after you approve its exact words.

**Messages to your phone:** under **Connected applications**, switch them on, install the free app **ntfy** and enter the name DAKZO shows. They pass through ntfy.sh. By default they say only that something finished or needs you. You cannot approve anything from the phone. **A message every morning** tells how many events the day has, what finished and what waits for you.

## Emergency stop

The red button ends all AI work at once and stays in force after a restart. DAKZO has no button to clear it: releasing the stop needs the separate procedure in `qualification/g02/REARM-RECOVERY.md`, which is not in operation yet. Use it only when you mean it.

## If something does not work

Open Connected applications to see what is missing. Settings has **Save support report**, which holds versions and error codes but no chats or file names.

## Final Windows test

1. Extract the whole package to a normal folder.
2. Start **DAKZO-Final-Test.exe**. It is not signed, so Windows may warn that the publisher is unknown.
3. Follow the page that opens. It leads you step by step through a separate copy with its own data. You can stop and continue later.
4. On the last page, choose **Save results file**.

The test changes no Windows settings and needs no administrator rights. It installs nothing. Steps that already passed on the owner’s computer are left out, and one button runs everything that needs nobody. The installer lies in the same folder, if you want this version as your normal DAKZO.
