# Security

Please report a security problem with [this private form](https://github.com/Mechming/git-grow/security/advisories/new) and not in a public issue. Only the maintainer can read it.

Tell what somebody could do with it and how to see it happen, best with a small repository or file. Fixes go into the newest version, older ones get none.

Problems that matter most here:

- A repository that makes git-grow run code, or read or write files that it should not
- Names or messages of a repository that run as a script in the page or the pictures
- A way to change the releases, the installer, the website or the action

## Check a download

GitHub signs where each release was built. This checks it:

```sh
gh attestation verify git-grow-Linux-X64.tar.gz --repo Mechming/git-grow
```
