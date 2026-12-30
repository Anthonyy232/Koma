require "yaml"

def fields(node)
  node.children.each_slice(2).to_h { |key, value| [key.value, value] }
end

def check_pin(path, lines, ref)
  return if ref.value.start_with?("./")

  version = lines[ref.end_line][ref.end_column..].strip
  return if ref.value.match?(/@[0-9a-f]{40}\z/) && version.match?(/\A# v\d+\.\d+\.\d+\z/)

  abort "#{path}:#{ref.start_line + 1}: pin #{ref.value} to a full commit SHA followed by its version"
end

workflows = Dir[".github/workflows/*.{yml,yaml}"]
actions = Dir[".github/actions/**/action.{yml,yaml}"]
abort "Missing workflows or local actions" if workflows.empty? || actions.empty?

(workflows + actions).each do |path|
  lines = File.readlines(path, encoding: "UTF-8")
  root = fields(YAML.parse(lines.join, filename: path).root)
  jobs = workflows.include?(path) ? fields(root.fetch("jobs")) : { "runs" => root.fetch("runs") }

  jobs.each do |name, node|
    job = fields(node)
    if job.key?("uses")
      check_pin(path, lines, job.fetch("uses"))
      next
    end

    if job.key?("runs-on") && job["timeout-minutes"]&.value !~ /\A[1-9]\d*\z/
      abort "#{path}:#{node.start_line + 1}: #{name} needs a positive timeout-minutes"
    end
    job.fetch("steps").children.each do |step|
      ref = fields(step)["uses"]
      check_pin(path, lines, ref) if ref
    end
  end
end

pin = File.read("exact3.commit").strip
abort "exact3.commit must contain one full Exact 3 commit SHA" unless pin.match?(/\A[0-9a-f]{40}\z/)
minimum = File.read("package.json")[/"packageManager":\s*"bun@(\d+\.\d+\.\d+)"/, 1]
setup = YAML.safe_load_file(".github/actions/setup/action.yml")
bun = setup.dig("runs", "steps").find { |step| step["uses"]&.start_with?("oven-sh/setup-bun@") }
version = bun&.dig("with", "bun-version")
unless minimum && version&.match?(/\A\d+\.\d+\.\d+\z/) && Gem::Version.new(version) >= Gem::Version.new(minimum)
  abort "Pin Bun in the setup action at or above the app's packageManager version (#{minimum})"
end
