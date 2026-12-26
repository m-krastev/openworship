/** Why the extra options for a program weren't taken, from the server's { code, option, these }
    (src/extra_options.rs): `these` are the ones that are. */
export function optionText(t, answer) {
  try {
    const { code, option, these } = JSON.parse(answer);
    return { said: t(`opt_${code}`).replace('{option}', () => option), these };
  } catch {
    return { said: t('opt_not_saved'), these: [] };
  }
}
