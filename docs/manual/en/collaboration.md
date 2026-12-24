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
<!-- help: Data management -->
### Connect to the server

1. Choose {cmd:data.cloud}.
2. Enter the address of the server and your personal access token. Your administrator tells you both.
3. Click **Connect**. The folders of your organization appear.

Use an address that begins with `https://`. With another one the token travels readable over the network, and the program warns you.

<a id="store-projects"></a>
### Store and open projects

* **Upload project** stores a copy of the open project in the selected folder and replaces an older copy of the same name. **Unpack documents and images** also puts its files into folders of their own.
* **Open project** on a stored project downloads it and opens the copy. If you have a project of that name, the program asks before it replaces it.
* A stored project can also be prepared for an older version of the program. Objects that the older version does not know can be lost.

Stored projects are not edited together. Whoever uploads last replaces the copy on the server.

<a id="share"></a>
<!-- help: Share -->
### Share with others

1. Click **Share…** on a folder or a project.
2. Add users or teams and choose **View**, **Limited** or **Edit**.
3. For people outside the organization enter the e-mail address and choose whether they may view or also download.
4. A date under **Share until** ends the share. Click **Apply**.

<a id="publish"></a>
### Show a project in the web browser

{cmd:file.publish_viewer} uploads the pages of the open project. Others open them in the browser, follow the jumps between devices, search, and add comments. The comments stay in the viewer. To bring comments into the project, use a PDF, see [comments](pages.md#comments).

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
