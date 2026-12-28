export function pathSegments(project: string | null, path: string) {
  if (!project) return [];
  const parts = path.split(/[\\/]/).filter(Boolean);
  const segments = [{ name: project, folder: "", file: false }];
  let folder = "";
  for (const [i, name] of parts.entries()) {
    const file = i === parts.length - 1;
    if (!file) folder = folder ? folder + "/" + name : name;
    segments.push({ name, folder, file });
  }
  return segments;
}
