# Built by scripts/build-rpm.sh, which passes pkg_version from Cargo.toml.
%global debug_package %{nil}

Name:           warren-tunnels
Version:        %{pkg_version}
Release:        1%{?dist}
Summary:        Desktop app that opens and closes SSM tunnels to RDS databases
License:        Proprietary
Source0:        %{name}-%{version}.tar.gz

Requires:       awscli2

%description
Runs startup checks such as aws sso login, then opens and closes Session
Manager port forwards to RDS databases. Hosts and ports are compiled in.

%prep
%autosetup

%build
cargo build --release --locked

%install
install -Dm755 ${CARGO_TARGET_DIR:-target}/release/%{name} %{buildroot}%{_bindir}/%{name}
install -Dm644 packaging/%{name}.desktop %{buildroot}%{_datadir}/applications/%{name}.desktop
install -Dm644 packaging/%{name}.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/%{name}.svg

%files
%{_bindir}/%{name}
%{_datadir}/applications/%{name}.desktop
%{_datadir}/icons/hicolor/scalable/apps/%{name}.svg
