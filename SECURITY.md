# Security

Fixes go into the latest version. Update before you report, in case it is already solved.

**Do not write the details of a vulnerability in a public issue.** Use **Security → Report a vulnerability** if you see that button. If not, open an issue that only says you have a security report, with no details, and you will get a private way to send it.

Tell what you can reach, the steps with made-up data, and the version. Never send real payments, keys or your database.

Of most interest: getting in without the password or key, one key opening another key's door, an assistant doing more than [its tools](README.md#built-for-assistants) allow, and text from a notice or an email being run or obeyed.

Known limits, not vulnerabilities: `APP_DEV=1` opens the app on purpose, and Penny expects an HTTPS proxy or tunnel in front of it outside your network.
