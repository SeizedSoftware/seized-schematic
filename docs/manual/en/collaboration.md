# Working together: server, cloud and web viewer

A server for your organization stores projects, parts and [master data](glossary.md#master-data), and shows projects in the web browser to people without the program. Without a server you share projects in a network folder. This chapter covers both.

## Basics

<a id="ways"></a>
### Three ways to share

| Way | Use |
|---|---|
| Project in a network folder | several people edit the same project at the same time, see [multi-user editing](projects.md) |
| Data management | projects are uploaded and opened as copies; parts, libraries and master data are shared |
| Web viewer | others look at pages in the browser and comment on them |

<a id="roles"></a>
### Rights

Your administrator installs the server and gives each member a role. What you see and may do depends on this role, and on what was shared with you. A guest can open projects in the web viewer. A user can also look at documents and images. A designer can also upload, download, share and delete.

## Proceed as follows

<a id="connect"></a>
<!-- help: #cloud_dashboard; Data management -->
### Sign in to the server

1. Choose {cmd:data.dashboard} and enter the address of the server. Your administrator tells you.
2. Click **Sign in in the browser**. The program shows a code, and the browser opens the page for it.
3. Sign in there as usual and type the code. The program is signed in.
4. If you belong to several organizations, choose one under **Select organization**.

With an account of the server itself you can also sign in under **With e-mail address and password**. **With an access token** is for computers without a person.

Use an address that begins with `https://`. With another one the sign-in travels readable over the network, and the program warns you.

The ribbon now has the tab **Online services** with a button for each service your roles include. The cloud button at the right of the ribbon tabs opens the dashboard: the same services, what is new, and **Sign out**. To work in another organization, sign out and in again. {cmd:data.cloud} shows the folders of your organization.

<a id="improvement-program"></a>
<!-- help: #improvement_program -->
### Decide about the improvement program

After the first sign-in the program asks once whether it may report how it is used. With **Yes** it sends one report to your company's server each time it ends: which commands and settings are used and how often, times, how many pages projects have, the version, the operating system and the screen. Names, addresses, paths, texts and content are never sent. With **No** nothing is sent. Change the choice in the dashboard or in your settings on the server under Privacy.

<a id="assistant"></a>
<!-- help: #assistant -->
### Ask the assistant

The assistant is there when your organization has set it up. Your messages, and what it reads for you, go to the AI service your organization chose. It can be wrong: check what it says.

1. Choose {cmd:tools.assistant}, or **Assistant…** in the dashboard, in data management or in the parts catalog.
2. Type a message, or click one of the ready-made ones. Enter sends it, Ctrl+Enter begins a new line.
3. Read the answer. The grey lines name the tools it used to look something up or change it.

It reads what your roles let you read on the server. In the open project it also makes changes, each of them one step you can undo. If it wants to delete many objects, it asks first: choose **Allow** or **Refuse**. **Stop** ends an answer.

Your chats are at the left, and only you can read them. **Rename…** and **Delete…** are above the messages. The same chats are in the browser on the page `/assistant/` of the server, where the assistant only reads. There administrators also enter the service, the model and the key.

<a id="network-settings"></a>
<!-- help: #network_settings -->
### Get through a proxy

1. Choose {cmd:tools.network}. If the program does not start, run `seized-schematic --network-settings`.
2. Under **Proxy** choose **This proxy:** and enter address, port, user name and password. Hosts under **Without the proxy** are reached directly.
3. Under **Connection** click **Start test**. Each address the program uses shows whether it was reached. **Export as CSV…** writes the result to a file for your support.
4. Click **Save**.

Under **General** you find the log file, the TLS version and the browser for the sign-in. The menu **Settings** exports the settings for other computers, without the password, and deletes the sign-in.

<a id="store-projects"></a>
### Store and open projects

* **Upload project** stores a copy of the open project in the selected folder and replaces an older copy of the same name. **Unpack documents and images** also puts its files into folders of their own.
* **Open project** on a stored project downloads it and opens the copy. If you have a project of that name, the program asks before it replaces it.
* A stored project can also be prepared for an older version of the program. Objects that the older version does not know can be lost.

In the browser, open **Data management** on the start page of the server. There you make folders, upload projects and files with **Upload…** or by dropping them into an open folder, look at PDFs, pictures and texts, and move things by dragging them onto a folder. A project from the browser is a backup, see [backups](projects.md#backup).

Stored projects are not edited together. Whoever uploads last replaces the copy on the server.

<a id="share"></a>
<!-- help: Share -->
### Share with others

1. Click **Share…** on a folder or a project.
2. Add users or teams and choose **View**, **Limited** or **Edit**.
3. For people outside the organization enter the e-mail address and choose whether they may view or also download. They get a mail with a link.
4. A date under **Share until** ends the share. Click **Apply**.

Whoever manages the users can also choose **Invite into the organization** for an address. That person gets an invitation to the organization and a mail about what you share.

<a id="publish"></a>
<!-- help: #web_viewer -->
### Show a project in the web browser

{cmd:file.publish_viewer} uploads the pages and 3D layouts of the open project. In the browser you publish a stored project: choose it in **Data management** and click **Publish**. Or add an archive in the viewer itself, with Add project… or New version…. The server then draws the pages, which takes a while. A project that is published again gets a new version, and everybody it is shared with gets a mail. The older versions stay in the list at the top.

Others open the project in the browser, search, and look at the 3D layouts. A click on a device frames it and lists the pages it is on (Shift+R). A project translated into several languages can be read in each of them. A click on a 3D object marks it and shows its name. To say that something is wrong, they draw a red-lining: choose the red pen and a tool, draw on the page, and describe it. A file is attached with the tool for attachments. With the status Review the project's owner gets a mail with a link, and with Rejected its creator gets one.

{cmd:view.web_viewer} shows the published project with its red-linings in a window of the program. There you read them, open attachments and set the status. Drawing them is for the browser: click **Open in the browser**. Where the system cannot show web pages in the window, it has a link instead. The first time, sign in in the window.

The red-linings stay in the viewer. To bring comments into the project, use a PDF, see [comments](pages.md#comments).

<a id="machine-documentation"></a>
<!-- help: Machine documentation -->
### Keep the documentation of a machine

Open **Machine documentation** on the start page of the server. It holds the schematics, manuals and tables of each machine, so that whoever services it finds them by the code on the enclosure. Admins see all documentations, designers see their own and those shared with them, everybody else sees what is shared with them.

1. Click Add documentation. Enter the data of the enclosure's type plate, or scan its code. An archive of another documentation can be imported instead.
2. Give it a name and a location. Its folders come from a template or from a folder on your computer.
3. Print the sticker and attach it to the machine. Whoever scans it opens the documentation.
4. Add files. A project archive goes to data management as well and opens in the web viewer. Files keep their older versions.

To put a stored project into a documentation from the program, open {cmd:data.cloud}, click **Machine documentation…** beside it and choose where it goes.

* Share gives members of your organization access to a whole documentation.
* Send gives a copy to somebody outside. It waits in their inbox for 30 days, and you can recall it until they import it. If you pass the sticker on, it leads to their documentation from then on, and yours gets a new code.
* Deleting a project here also deletes it in data management and in the web viewer.

The camera works only if the server is reached over HTTPS. Otherwise, take a picture and upload it.

<a id="account"></a>
### Your account in the browser

Open the address of the server in the browser. If you are invited, follow the link in the mail. Register with your e-mail address: the server mails you a code, then you choose a password. If your organization uses Microsoft or Google accounts, sign in with yours instead.

* The start page shows the products you have a role in. The bell lists news, for example a project that was published for you.
* The menu at your name leads to your settings and to your other organizations.
* In the settings under Signing in you set up two factors with an authenticator app, link other accounts and create access tokens for scripts. Store the recovery codes: they let you in when you lose the phone.
* Whoever manages the users invites people, gives each a role in every product and groups them in teams under User management. A role template gives new users their roles.
* In the viewer, Offline keeps a project in this browser. Signing out deletes it there.

<a id="cloud-parts"></a>
### Share parts and master data

* **Use as parts database** makes a database on the server your [parts database](parts.md). A copy lies on your computer, so you can work without a network. The program says when the server has newer data, or when your copy has changes to upload.
* {cmd:data.cloud_master_data} compares symbol libraries, forms, [schemes](glossary.md#scheme) and other master data with the server. Choose per item whether to download or upload.
* **Library collections** hold the parts that designers of your organization have released. Used as your parts database, a collection is write-protected. It is updated only when you ask for it.

<a id="library"></a>
<!-- help: Use library collection -->
### Keep the organization's parts in the library

Open **Parts library** on the start page of the server. Designers change it, everybody else sees what is released.

1. Make a part, or bring parts in: from a parts package, or from the catalog portal. A search with five characters or more also shows what the catalog has. Before an import, the page lists the values it replaces.
2. Check the parts marked as invalid. Each names what is wrong, for example an unknown unit.
3. Release the parts. A part that refers to parts not released names them, and you can release all together. Editing a released part makes a draft, and the others keep the last release until you release again.
4. Put parts into a collection and share it with all users.

Accessory lists, accessory placements and documents have tabs of their own and are released in the same way. In the settings you choose the decimal separator and which properties the list of parts shows.

To work with a collection in the program, open {cmd:data.cloud} and click **Use as parts database** beside it. Choose the directory scheme that takes the macros of its parts. A macro of the same name is overwritten there, so you can also have a new scheme made with folders of its own.

<a id="migrate"></a>
<!-- help: Migrate to data management -->
### Move a library collection into a parts database

**Migrate…** beside a collection copies its parts into a parts database on the server, so that you can edit them there. This needs the role of a designer.

1. Check the collection and click **Next**.
2. Choose an existing parts database or name a new one.
3. Choose a master data scheme that takes the documents, or leave them in the library.
4. Check the overview and click **Migrate**. The newest state of each part is taken, also of drafts.

## Reference

<a id="server"></a>
### For administrators

The server is a separate program, `seized-server`. How to install it, make users and tokens, and make backups is described in `docs/deployment.md` of the program's source.

Before you upgrade a server, stop it and copy its whole data folder to a safe place. The new version converts the database at its first start. An older version cannot read it afterwards, so this copy is the only way back.
