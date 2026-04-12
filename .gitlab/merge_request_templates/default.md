## Description

<!-- Describe which problem is solved / which feature is implemented? -->


<!-- Are there are noteworthy design decisions beyond what was already agreed upon
     (in issues or other communication with the maintainers) on any level (data
     structures, business logic / service behavior, algorithms) that shaped the MR?
     If so, uncomment the next section and list & briefly explain them. -->
<!--
### Additional design decisions that shaped the MR
-->


<!-- If there are any breaking changes (API, persistent data, settings, clients, ...) of
     the SCL as a whole or the Compute API, uncomment the next section and list them. -->
<!--
### Breaking changes
-->


Closes: (insert issue ID(s) here)

## Checklist for MR author

<!-- Delete the check mark or the cross in front of the statement for the following items: -->

- :white_check_mark: / :x: This MR does not introduce new functionality without corresponding unit or integration **tests**.
  <!-- If not: what is untested and why? Is there an issue to address it in the future? -->
- :white_check_mark: / :x: This MR does not introduce structs / enums that could represent **illegal state**.
  <!-- If not: why? -->
- :white_check_mark: / :x: I am not aware of new interactions that could be prone to **race conditions**.
  <!-- If not: which interactions could be affected, which measures were taken to avoid / prevented them? -->
- :white_check_mark: / :x: I have no **security related reservations or thoughts** I would like to share about the changes introduced by this MR.
  <!-- If not: which concerns do you have? -->

<!-- Mandatory items must be checked: -->

- [ ] The **documentation** in `docs` (architecture, developer, operator, user) is (still) in line with the changes of the MR.
- [ ] The MR adheres to the [**Developer Guidelines**](https://scl-management-a78dba.gitlab.io/for_developers/before_you_start/). The [**Contribution Workflow**](https://scl-management-a78dba.gitlab.io/for_developers/contribution_workflow/) was followed, including:
  - [ ] All commits are atomic and have proper commit messages (what + why and/or link to the issue).
  - [ ] All commit messages include my [sign-off](https://wiki.linuxfoundation.org/dco) at the end as an explicit agreement to the terms of the `DCO.txt` or https://developercertificate.org/ of this project.
  - [ ] I followed the code [documentation guideline](https://scl-management-a78dba.gitlab.io/for_developers/code_documentation_guideline/) and the [formatting guideline](https://scl-management-a78dba.gitlab.io/for_developers/code_formatting_guideline/).

## Checklist for MR reviewers

- [ ] All commits include a sign-off in the format `Signed-off-by: Joe Smith <joe.smith@email.com>`.

Note: Approving the MR is equivalent to confirming all items below.

- I reviewed the changes.
- I reviewed the commits.
- I reviewed the statements made in the MR template; they are correct as far as I can judge. I have nothing to criticize.
- New code in core components has good testability.
- I reviewed the related Issue(s). All stated tasks have been addressed. The changes reflect the issue decisions.
